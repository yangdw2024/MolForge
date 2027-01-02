//! HTTP routes group: `workspace`.

#![allow(unused_imports, unused_variables)]

use crate::security::{
    mask_preferences, sanitize_disk_dir, sanitize_disk_path, sanitize_engine_override,
    validate_ai_base_url, validate_skill_source,
};
use crate::state::{
    bin_response, contrast_text, dispatch_analysis, err_response, format_calchem_json,
    hex_color, json_response, parse_vec3, read_energy_from_qc_file, AppState, HttpResponse,
};
use base64::Engine as _;
use molforge_core::commands::{CommandBus, EditCommand};
use molforge_core::engines;
use molforge_core::presets;
use molforge_core::python_worker;
use molforge_core::qc;
use molforge_core::skills;
use molforge_core::summary;
use molforge_core::workflow;
use molforge_core::{binary, chemistry, delivery, elements, io, provenance, topology};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tiny_http::{Method, Request};

const MAX_ROUTE_TEXT_BYTES: usize = 1_048_576;
const MAX_JOB_LABEL_BYTES: usize = 256;
const MAX_JOB_KIND_BYTES: usize = 128;
const MAX_QUERY_BYTES: usize = 4_096;

fn require_object(body: &Value) -> Result<(), String> {
    if body.is_object() {
        Ok(())
    } else {
        Err("request body must be a JSON object".to_string())
    }
}

fn validated_text(
    body: &Value,
    field: &str,
    max_bytes: usize,
    allow_newlines: bool,
) -> Result<String, String> {
    let Some(value) = body.get(field) else {
        return Err(format!("{field} is required"));
    };
    let Some(raw) = value.as_str() else {
        return Err(format!("{field} must be a string"));
    };
    let text = raw.trim();
    if text.is_empty() {
        return Err(format!("{field} must not be empty"));
    }
    if text.len() > max_bytes {
        return Err(format!("{field} exceeds the {max_bytes}-byte limit"));
    }
    if text.chars().any(|c| c == '\0' || (!allow_newlines && c.is_control())) {
        return Err(format!("{field} contains forbidden control characters"));
    }
    Ok(text.to_string())
}

fn validated_identifier(body: &Value, field: &str) -> Result<String, String> {
    let id = validated_text(body, field, 256, false)?;
    if id.contains('/') || id.contains('\\') || id.split(['/', '\\']).any(|part| part == "..") {
        return Err(format!("{field} contains a path traversal sequence"));
    }
    Ok(id)
}

fn validate_hub_id(st: &molforge_core::hub::HubRegistry, id: &str, paths: &molforge_core::engines::EnginePaths, python_exe: Option<&std::path::Path>) -> bool {
    st.list_resources(paths, python_exe, None, None)
        .iter()
        .any(|resource| resource.id == id)
}


pub fn handle(
    method: Method,
    path: &str,
    req: &mut Request,
    state: &Arc<Mutex<AppState>>,
) -> HttpResponse {
    match (method, path) {
        (Method::Get, "/api/engines/status") => {
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            let list = engines::probe_all(&st.engine_paths, st.python_exe.as_deref());
            json_response(
                200,
                &json!({
                    "engines": list,
                    "calchem_basis_sets": ["STO-3G", "3-21G", "6-31G", "6-31G*", "cc-pVDZ", "def2-SVP", "def2-TZVP"],
                }),
            )
        }
        (Method::Get, "/api/jobs") => {
            let jobs = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                st.jobs.clone()
            };
            json_response(200, &json!({ "jobs": jobs.list() }))
        }
        (Method::Get, "/api/preferences") => {
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            json_response(200, &mask_preferences(&st.preferences))
        }
        (Method::Post, "/api/preferences") => {
            let body = parse_json_body!(req);
            if let Some(value) = body.get("ai_base_url") {
                let Some(url) = value.as_str() else {
                    return err_response(400, "ai_base_url must be a string");
                };
                if !url.trim().is_empty() {
                    if let Err(msg) = validate_ai_base_url(url) {
                        return err_response(400, msg);
                    }
                }
            }
            if let Some(value) = body.get("ai_api_key") {
                if !value.is_string() {
                    return err_response(400, "ai_api_key must be a string");
                }
            }
            if let Some(url) = body.get("base_url").and_then(|v| v.as_str()) {
                if !url.trim().is_empty() {
                    if let Err(msg) = validate_ai_base_url(url) {
                        return err_response(400, msg);
                    }
                }
            } else if body.get("base_url").is_some() {
                return err_response(400, "base_url must be a string");
            }
            if let Some(src) = body.as_object() {
                for (k, v) in src {
                    if let Some(tool_id) = k.strip_suffix("_path") {
                        if matches!(
                            tool_id,
                            "multiwfn" | "xtb" | "orca" | "gaussian" | "g16" | "gromacs" | "gmx" | "vmd" | "openbabel" | "obabel" | "calchem" | "rest" | "qchem" | "cp2k" | "vasp" | "dynamol" | "lammps" | "lmp" | "wavecraft" | "molnova" | "osra" | "python"
                        ) {
                            let Some(raw) = v.as_str() else {
                                return err_response(400, format!("{k} must be a string path"));
                            };
                            if !raw.trim().is_empty() {
                                if let Err(msg) = sanitize_engine_override(tool_id, raw) {
                                    return err_response(400, msg);
                                }
                            }
                        }
                    } else if k == "engine_overrides" {
                        if let Some(ov_map) = v.as_object() {
                            for (tool_id, ov_val) in ov_map {
                                let Some(raw) = ov_val.as_str() else {
                                    return err_response(400, format!("engine_overrides.{tool_id} must be a string path"));
                                };
                                if !raw.trim().is_empty() {
                                    if let Err(msg) = sanitize_engine_override(tool_id, raw) {
                                        return err_response(400, msg);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            if let (Some(dst), Some(src)) = (st.preferences.as_object_mut(), body.as_object()) {
                for (k, v) in src {
                    if k == "ai_api_key" || k == "api_key" {
                        if let Some(s) = v.as_str() {
                            if s == "****" || s.contains("...") {
                                continue;
                            }
                        }
                    }
                    dst.insert(k.clone(), v.clone());
                }
            }
            json_response(200, &mask_preferences(&st.preferences))
        }
        (Method::Post, "/api/jobs/submit") => {
            let body = parse_json_body!(req);
            if let Err(msg) = require_object(&body) {
                return err_response(400, msg);
            }
            let kind = match validated_text(&body, "kind", MAX_JOB_KIND_BYTES, false) {
                Ok(value) => value,
                Err(msg) => return err_response(400, msg),
            };
            const VALID_JOB_KINDS: &[&str] = &[
                "tight_binding", "analysis", "clean_3d", "xtb_opt", "xtb_sp", "xtb",
                "orca_sp", "orca_opt", "gaussian_sp", "gaussian_opt", "calchem_sp",
                "calchem_opt", "md_rdf", "trajectory_rdf", "analysis_tb",
            ];
            if !VALID_JOB_KINDS.contains(&kind.as_str()) {
                return err_response(400, format!("unsupported job kind '{kind}'"));
            }
            let label = match body.get("label") {
                None => "Background Job".to_string(),
                Some(_) => match validated_text(&body, "label", MAX_JOB_LABEL_BYTES, false) {
                    Ok(value) => value,
                    Err(msg) => return err_response(400, msg),
                },
            };
            let params = match body.get("params") {
                None => json!({}),
                Some(value) if value.is_object() => value.clone(),
                Some(_) => return err_response(400, "params must be a JSON object"),
            };
            for field in ["method", "basis", "keywords"] {
                if body.get("params").and_then(|p| p.get(field)).is_some() {
                    if let Err(msg) = validated_text(&params, field, 256, false) {
                        return err_response(400, msg);
                    }
                }
            }
            if let Some(input_file) = params.get("input_file") {
                let Some(raw) = input_file.as_str() else {
                    return err_response(400, "params.input_file must be a string path");
                };
                if let Err(msg) = sanitize_disk_path(
                    raw,
                    &["log", "out", "fchk", "fch", "wfn", "wfx", "molden", "txt", "dat", "cub", "cube"],
                ) {
                    return err_response(400, msg);
                }
            }
            let (mol, jobs, doc_name, rev, paths, py_exe) = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                (
                    st.bus.mol.clone(),
                    st.jobs.clone(),
                    st.bus.mol.name.clone(),
                    st.bus.mol.revision,
                    st.engine_paths.clone(),
                    st.python_exe.clone(),
                )
            };
            let kind_bg = kind.clone();
            // 真实分派：每种后台任务都跑真引擎；缺失/失败诚实报错，绝不假完成。
            let job = jobs.submit(kind, label, doc_name, rev, params.clone(), move |_cancel| {
                let method = params["method"].as_str().unwrap_or("B3LYP");
                let basis = params["basis"].as_str().unwrap_or("def2-SVP");
                let optimize = params["optimize"].as_bool().unwrap_or(false);
                match kind_bg.as_str() {
                    "tight_binding" | "analysis_tb" => {
                        let res = qc::run_tight_binding(&mol).map_err(|e| e.to_string())?;
                        Ok(json!(res))
                    }
                    "analysis" => {
                        let aid = params["analysis_id"].as_str().unwrap_or("CORE-01");
                        let inp = params["input_file"].as_str();
                        let (ok, payload) = dispatch_analysis(&mol, aid, inp, &paths)?;
                        if !ok {
                            let summary = payload["result"]["summary"]
                                .as_str()
                                .or_else(|| payload["result"]["message"].as_str())
                                .unwrap_or("分析未产生可用结果")
                                .to_string();
                            return Err(summary);
                        }
                        Ok(payload["result"].clone())
                    }
                    "clean_3d" => {
                        let positions = python_worker::clean_3d_via_worker(py_exe.as_deref(), &mol);
                        if positions.is_empty() {
                            return Err("当前分子为空，无法执行 3D 构象弛豫".into());
                        }
                        Ok(json!({
                            "ok": true,
                            "relaxed_atoms": positions.len(),
                            "positions": positions,
                        }))
                    }
                    "xtb_opt" | "xtb_sp" | "xtb" => {
                        let (chg, mult, _) = summary::resolve_spin_state(&mol);
                        let res = engines::run_xtb_native(
                            &mol,
                            "gfn2",
                            kind_bg != "xtb_sp",
                            chg,
                            mult.saturating_sub(1),
                            &paths,
                        )
                        .map_err(|e| e.to_string())?;
                        if res.exit_code != 0 {
                            return Err(format!("xtb 退出码 {}", res.exit_code));
                        }
                        Ok(json!(res))
                    }
                    "orca_sp" | "orca_opt" | "gaussian_sp" | "gaussian_opt" => {
                        let engine = if kind_bg.starts_with("orca") { "orca" } else { "gaussian" };
                        let keywords = params["keywords"].as_str().unwrap_or("");
                        let res = engines::run_external_native(
                            &mol,
                            engine,
                            keywords,
                            method,
                            basis,
                            optimize || kind_bg.ends_with("_opt"),
                            None,
                            &paths,
                        )
                        .map_err(|e| e.to_string())?;
                        if res.timed_out {
                            return Err("外部引擎超时（600s 护栏）".into());
                        }
                        if res.exit_code != 0 {
                            let tail: String = res
                                .stdout
                                .lines()
                                .rev()
                                .take(8)
                                .collect::<Vec<_>>()
                                .into_iter()
                                .rev()
                                .collect::<Vec<_>>()
                                .join(" | ");
                            return Err(format!(
                                "{engine} 退出码 {}（workdir: {}）{}",
                                res.exit_code,
                                res.workdir,
                                if tail.is_empty() { String::new() } else { format!(" stdout尾: {tail}") }
                            ));
                        }
                        Ok(json!(res))
                    }
                    "calchem_sp" | "calchem_opt" => {
                        let (chg, mult, _) = summary::resolve_spin_state(&mol);
                        let cc_method = params["method"].as_str().unwrap_or("HF");
                        let cc_basis = params["basis"].as_str().unwrap_or("STO-3G");
                        let is_opt = optimize || kind_bg == "calchem_opt";
                        let res = qc::run_calchem(
                            &mol,
                            cc_method,
                            cc_basis,
                            chg,
                            mult as usize,
                            is_opt,
                        )
                        .map_err(|e| e.to_string())?;
                        if !res.available {
                            return Err(res.message);
                        }
                        Ok(format_calchem_json(&res, is_opt))
                    }
                    "md_rdf" | "trajectory_rdf" => {
                        let r_max = params["r_max"].as_f64().unwrap_or(12.0);
                        let n_bins = params["n_bins"].as_u64().unwrap_or(80) as usize;
                        let res = engines::compute_pairwise_rdf(&mol, r_max, n_bins)
                            .map_err(|e| e.to_string())?;
                        Ok(json!({
                            "ok": true,
                            "rdf": res,
                        }))
                    }
                    other => Err(format!("未知后台任务类型 '{other}'，拒绝假完成")),
                }
            });
            json_response(200, &json!({ "ok": true, "job": job }))
        }
        (Method::Post, "/api/engines/configure") => {
            let body = parse_json_body!(req);
            let Some(engine) = body["tool_id"].as_str().or_else(|| body["engine"].as_str()) else {
                return err_response(400, "tool_id is required");
            };
            let path = body["executable_path"]
                .as_str()
                .or_else(|| body["path"].as_str())
                .unwrap_or("")
                .trim();
            if (body.get("executable_path").is_some() && !body["executable_path"].is_string())
                || (body.get("path").is_some() && !body["path"].is_string())
            {
                return err_response(400, "executable_path must be a string");
            }
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            if path.is_empty() {
                st.engine_paths.overrides.remove(engine);
            } else {
                let safe_exe = match sanitize_engine_override(engine, path) {
                    Ok(sp) => sp,
                    Err(e) => return err_response(400, e),
                };
                st.engine_paths
                    .overrides
                    .insert(engine.to_string(), safe_exe.to_string_lossy().to_string());
            }
            let list = engines::probe_all(&st.engine_paths, st.python_exe.as_deref());
            json_response(
                200,
                &json!({
                    "ok": true,
                    "engines": list,
                    "calchem_basis_sets": ["STO-3G", "3-21G", "6-31G", "6-31G*", "cc-pVDZ", "def2-SVP", "def2-TZVP"],
                }),
            )
        }
        (Method::Post, "/api/jobs/cancel") => {
            let body = parse_json_body!(req);
            if let Err(msg) = require_object(&body) {
                return err_response(400, msg);
            }
            let id_value = body.get("job_id").or_else(|| body.get("id"));
            let Some(value) = id_value else {
                return err_response(400, "job_id is required");
            };
            let Some(id) = value.as_str() else {
                return err_response(400, "job_id must be a string");
            };
            let id = id.trim();
            if id.is_empty() || id.len() > 128 || id.chars().any(|c| c == '\0' || c.is_control()) {
                return err_response(400, "job_id is invalid");
            }
            let jobs = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                st.jobs.clone()
            };
            match jobs.cancel(id) {
                Some(job) => json_response(200, &json!({ "ok": true, "job": job })),
                None => err_response(404, format!("job '{id}' not found")),
            }
        }
        (Method::Get, "/api/hub/resources") => {
            let query_str = req.url().split('?').nth(1).unwrap_or("");
            let mut q: Option<String> = None;
            let mut kind: Option<String> = None;
            for pair in query_str.split('&') {
                if let Some((k, v)) = pair.split_once('=') {
                    let decoded = v.replace('+', " ");
                    if decoded.len() > MAX_QUERY_BYTES || decoded.chars().any(|c| c == '\0' || c.is_control()) {
                        return err_response(400, "hub query contains invalid or oversized input");
                    }
                    match k {
                        "query" | "q" => q = Some(decoded),
                        "kind" => kind = Some(decoded),
                        _ => {}
                    }
                }
            }
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            let items = st.hub.list_resources(
                &st.engine_paths,
                st.python_exe.as_deref(),
                q.as_deref(),
                kind.as_deref(),
            );
            json_response(200, &json!({ "ok": true, "items": items }))
        }
        (Method::Get, "/api/hub/capabilities") => {
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            let eng = engines::probe_all(&st.engine_paths, st.python_exe.as_deref());
            let caps = st.hub.capabilities(&eng);
            json_response(200, &json!({ "ok": true, "capabilities": caps }))
        }
        (Method::Post, "/api/hub/favorite") => {
            let body = parse_json_body!(req);
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let id = match validated_identifier(&body, "id") {
                Ok(value) => value,
                Err(msg) => return err_response(400, msg),
            };
            if !validate_hub_id(&st.hub, &id, &st.engine_paths, st.python_exe.as_deref()) {
                return err_response(404, format!("unknown hub resource '{id}'"));
            }
            let favorite = st.hub.toggle_favorite(&id);
            json_response(200, &json!({ "ok": true, "id": id, "favorite": favorite }))
        }
        (Method::Post, "/api/hub/pin") => {
            let body = parse_json_body!(req);
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let id = match validated_identifier(&body, "id") {
                Ok(value) => value,
                Err(msg) => return err_response(400, msg),
            };
            if !validate_hub_id(&st.hub, &id, &st.engine_paths, st.python_exe.as_deref()) {
                return err_response(404, format!("unknown hub resource '{id}'"));
            }
            let pinned = st.hub.toggle_pin(&id);
            json_response(200, &json!({ "ok": true, "id": id, "pinned": pinned }))
        }
        (Method::Post, "/api/hub/install") => {
            let body = parse_json_body!(req);
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let id = match validated_identifier(&body, "id") {
                Ok(value) => value,
                Err(msg) => return err_response(400, msg),
            };
            if !validate_hub_id(&st.hub, &id, &st.engine_paths, st.python_exe.as_deref()) {
                return err_response(404, format!("unknown hub resource '{id}'"));
            }
            if !st.hub.install_resource(&id) {
                return err_response(400, format!("hub resource '{id}' is not installable"));
            }
            json_response(200, &json!({ "ok": true, "id": id }))
        }
        (Method::Post, "/api/hub/uninstall_impact") => {
            let body = parse_json_body!(req);
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            let id = match validated_identifier(&body, "id") {
                Ok(value) => value,
                Err(msg) => return err_response(400, msg),
            };
            if !validate_hub_id(&st.hub, &id, &st.engine_paths, st.python_exe.as_deref()) {
                return err_response(404, format!("unknown hub resource '{id}'"));
            }
            let impact = st
                .hub
                .uninstall_impact(&id, &st.engine_paths, st.python_exe.as_deref());
            json_response(200, &json!({ "ok": true, "impact": impact }))
        }
        (Method::Post, "/api/skills/import") => {
            let body = parse_json_body!(req);
            let markdown = body["markdown"].as_str().unwrap_or("");
            let source = match body.get("source") {
                None => "local://imported-skill",
                Some(value) => {
                    let Some(source) = value.as_str() else {
                        return err_response(400, "source must be a string");
                    };
                    if let Err(msg) = validate_skill_source(source) {
                        return err_response(400, msg);
                    }
                    source
                }
            };
            let caps: Vec<String> = body["capabilities"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            match skills::parse_skill_md(markdown, source, caps, false) {
                Ok(pkg) => {
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.hub.skills.retain(|s| s.id != pkg.id);
                    st.hub.skills.push(pkg.clone());
                    json_response(200, &json!({ "ok": true, "skill": pkg }))
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Get, "/api/workflows/catalog") => {
            json_response(200, &json!({ "ok": true, "workflows": workflow::builtin_workflows() }))
        }
        (Method::Get, "/api/workflows/runs") => {
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            json_response(200, &json!({ "ok": true, "runs": st.workflow_runs }))
        }
        (Method::Post, "/api/workflows/run") => {
            let body = parse_json_body!(req);
            if let Err(msg) = require_object(&body) {
                return err_response(400, msg);
            }
            let wf_id = match validated_identifier(&body, "workflow_id") {
                Ok(value) => value,
                Err(msg) => return err_response(400, msg),
            };
            let approved = match body.get("approved") {
                None => false,
                Some(value) => match value.as_bool() {
                    Some(value) => value,
                    None => return err_response(400, "approved must be a boolean"),
                },
            };
            let param_overrides = body.get("params").cloned();
            if let Some(params) = &param_overrides {
                if !params.is_object() {
                    return err_response(400, "params must be a JSON object");
                }
            }
            let Some(spec) = workflow::builtin_workflows()
                .into_iter()
                .find(|w| w.id == wf_id)
            else {
                return err_response(404, format!("unknown workflow '{wf_id}'"));
            };
            let run = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                workflow::execute_workflow(
                    &spec,
                    &st.bus.mol,
                    &st.hub,
                    &st.engine_paths,
                    st.python_exe.as_deref(),
                    approved,
                    param_overrides.as_ref(),
                )
            };
            match run {
                Ok(r) => {
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.workflow_runs.insert(0, r.clone());
                    if st.workflow_runs.len() > 50 {
                        st.workflow_runs.truncate(50);
                    }
                    json_response(200, &json!({ "ok": true, "run": r }))
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/ai/chat") => {
            let body = parse_json_body!(req);
            let prompt = body["prompt"].as_str().unwrap_or("").trim().to_string();
            if prompt.is_empty() {
                return err_response(400, "提问内容不能为空");
            }

            let (doc_summary, prefs, mol_clone) = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                (st.doc_summary(), st.preferences.clone(), st.bus.mol.clone())
            };

            let mut reply_parts = Vec::new();
            let mut blocks = Vec::new();

            blocks.push(json!({
                "type": "metrics_card",
                "title": format!("{} · 结构化学态", doc_summary.name),
                "items": [
                    { "label": "化学式", "value": doc_summary.formula },
                    { "label": "原子 / 键数", "value": format!("{} / {}", doc_summary.num_atoms, doc_summary.num_bonds) },
                    { "label": "电荷 / 自旋态", "value": format!("{} / {}", doc_summary.charge, doc_summary.spin_label) },
                    { "label": "几何形态", "value": doc_summary.geometry_label }
                ]
            }));

            let tb_res = if mol_clone.atoms.len() >= 2 {
                qc::run_tight_binding(&mol_clone).ok()
            } else {
                None
            };

            if let Some(tb) = &tb_res {
                let h_val = tb.homo_ev.unwrap_or(0.0);
                let l_val = tb.lumo_ev.unwrap_or(0.0);
                let g_val = tb.gap_ev.unwrap_or((l_val - h_val).abs());
                let s1_str = if let Some(t) = tb.transitions.first() {
                    format!("{:.1} nm (f={:.3})", t.wavelength_nm, t.oscillator_f)
                } else {
                    "—".to_string()
                };

                blocks.push(json!({
                    "type": "orbital_card",
                    "title": format!("前线分子轨道 (紧束缚求解) · {}", doc_summary.name),
                    "homo_ev": (h_val * 1000.0).round() / 1000.0,
                    "lumo_ev": (l_val * 1000.0).round() / 1000.0,
                    "gap_ev": (g_val * 1000.0).round() / 1000.0,
                    "s1_text": s1_str,
                    "model_note": "杂原子紧束缚半经验模型（非 PM6 实算）"
                }));
            }

            blocks.push(json!({
                "type": "action_row",
                "title": "快捷科研操作建议",
                "actions": [
                    { "label": "3D 几何优化", "action": "clean_3d" },
                    { "label": "CalChem 密度泛函实算", "action": "run_calchem" },
                    { "label": "导出 Gaussian GJF 输入", "action": "export_gjf" }
                ]
            }));

            let lower = prompt.to_ascii_lowercase();
            // 仅显式"生成/构建/加载 + 预设名"才替换文档；"画/分析/轨道"等咨询绝不触碰文档
            let explicit_build = (lower.contains("生成") || lower.contains("构建") || lower.contains("加载") || lower.contains("build"))
                && !lower.contains("画") && !lower.contains("轨道") && !lower.contains("分析");
            let mut document_replaced = false;
            if explicit_build {
                let mut built_preset = None;
                if lower.contains("咖啡因") || lower.contains("caffeine") { built_preset = Some("caffeine"); }
                else if lower.contains("苯") || lower.contains("benzene") { built_preset = Some("benzene"); }
                else if lower.contains("阿司匹林") || lower.contains("aspirin") { built_preset = Some("aspirin"); }
                else if lower.contains("水") || lower.contains("water") { built_preset = Some("water"); }
                else if lower.contains("乙醇") || lower.contains("ethanol") { built_preset = Some("ethanol"); }

                if let Some(pname) = built_preset {
                    if let Some(new_mol) = presets::build_preset(pname) {
                        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                        st.bus = CommandBus::new(new_mol);
                        document_replaced = true;
                        reply_parts.push(format!("已按您的显式指令加载并构建 **{pname}** 分子结构（文档已替换，可撤销历史已清空）。"));
                    }
                }
            }

            // 设置页字段(api_key/base_url/model)与历史字段(ai_*)双兼容；零硬编码默认地址/模型
            let base_url = prefs["ai_base_url"]
                .as_str()
                .or_else(|| prefs["base_url"].as_str())
                .unwrap_or("")
                .trim();
            if !base_url.is_empty() {
                if let Err(msg) = validate_ai_base_url(base_url) {
                    return err_response(400, msg);
                }
            }
            let api_key = prefs["ai_api_key"]
                .as_str()
                .or_else(|| prefs["api_key"].as_str())
                .unwrap_or("");
            let model = prefs["ai_model"]
                .as_str()
                .or_else(|| prefs["model"].as_str())
                .unwrap_or("")
                .trim();

            let sys_prompt = "你是 MolForge Studio 的 AI 科学计算副驾驶，专精于有机半导体、量子化学、分子动力学与材料设计。请以严谨简明的科研语言回答，对化学式与物理量使用 KaTeX/LaTeX 格式（如 $E_g$, $\\text{HOMO}$）。";
            let user_context = format!(
                "当前分子: {} (化学式: {}, {} 原子, {} 键, 电荷: {}, 自旋: {})。用户问题: {}",
                doc_summary.name, doc_summary.formula, doc_summary.num_atoms, doc_summary.num_bonds, doc_summary.charge, doc_summary.spin_label, prompt
            );

            let mut offline = false;
            let mut offline_reason = String::new();
            if base_url.is_empty() || model.is_empty() || api_key.trim().is_empty() {
                offline = true;
                offline_reason = "未完整配置 AI Base URL / Model / API Key（偏好设置 → AI 副驾驶）".into();
            } else {
                match python_worker::ai_chat_request(base_url, api_key, model, sys_prompt, &user_context) {
                    Ok(ai_reply) => {
                        reply_parts.push(ai_reply);
                    }
                    Err(e) => {
                        offline = true;
                        offline_reason = format!("AI 接口请求失败：{e}");
                    }
                }
            }
            if offline {
                // 诚实降级：明确标注离线模板，绝不冒充真实 AI 回答
                let local = if let Some(tb) = &tb_res {
                    let h_val = tb.homo_ev.unwrap_or(0.0);
                    let l_val = tb.lumo_ev.unwrap_or(0.0);
                    let g_val = tb.gap_ev.unwrap_or((l_val - h_val).abs());
                    format!(
                        "当前分子 **{}**（`{}`）经前线轨道紧束缚分析得到：$\\text{{HOMO}} = {:.3}\\text{{ eV}}$，$\\text{{LUMO}} = {:.3}\\text{{ eV}}$，基础能隙 $E_g = {:.3}\\text{{ eV}}$。建议检查分子共轭平面性以进一步提升吸收波长。",
                        doc_summary.name, doc_summary.formula, h_val, l_val, g_val
                    )
                } else {
                    format!(
                        "已分析当前分子 **{}**（`{}`）。当前包含 {} 个原子与 {} 条化学键。可执行“3D 几何优化”或“CalChem 量化计算”以获取精确基态物理参数。",
                        doc_summary.name, doc_summary.formula, doc_summary.num_atoms, doc_summary.num_bonds
                    )
                };
                reply_parts.push(format!("【离线降级·本地紧束缚模板，非 AI 生成】原因：{offline_reason}\n\n{local}"));
            }

            let latest_summary = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                st.doc_summary()
            };

            json_response(200, &json!({
                "ok": true,
                "reply": reply_parts.join("\n\n"),
                "a2ui_blocks": blocks,
                "offline": offline,
                "offline_reason": offline_reason,
                "document_replaced": document_replaced,
                "document": latest_summary
            }))
        }
        (Method::Post, "/api/delivery/build_package") => {
            let body = parse_json_body!(req);
            let req_pkg: delivery::DeliveryPackageRequest = match serde_json::from_value(body) {
                Ok(v) => v,
                Err(e) => return err_response(400, format!("invalid delivery request: {e}")),
            };
            if let Err(msg) = sanitize_disk_dir(&req_pkg.output_dir) {
                return err_response(400, msg);
            }
            for raw in &req_pkg.input_paths {
                if let Err(msg) = sanitize_disk_path(
                    raw,
                    &["xyz", "pdb", "gro", "mol", "sdf", "mol2", "cdxml"],
                ) {
                    return err_response(400, msg);
                }
            }
            if let Some(raw) = req_pkg.reference_path.as_deref().filter(|s| !s.trim().is_empty()) {
                if let Err(msg) = sanitize_disk_path(
                    raw,
                    &["xyz", "pdb", "gro", "mol", "sdf", "mol2", "cdxml"],
                ) {
                    return err_response(400, msg);
                }
            }
            if let Some(raw) = req_pkg.asset_dir.as_deref().filter(|s| !s.trim().is_empty()) {
                if let Err(msg) = sanitize_disk_dir(raw) {
                    return err_response(400, msg);
                }
            }
            match delivery::build_collaborator_delivery_package(&req_pkg) {
                Ok(res) => json_response(200, &json!(res)),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/provenance/export") => {
            let body = parse_json_body!(req);
            let req_prov: provenance::ProvenanceExportRequest =
                match serde_json::from_value(body) {
                    Ok(v) => v,
                    Err(e) => return err_response(400, format!("invalid provenance request: {e}")),
                };
            if let Some(raw) = req_prov.output_dir.as_deref().filter(|s| !s.trim().is_empty()) {
                if let Err(msg) = sanitize_disk_dir(raw) {
                    return err_response(400, msg);
                }
            }
            if let Some(paths) = req_prov.artifact_paths.as_deref() {
                for raw in paths {
                    if raw.trim().is_empty() {
                        continue;
                    }
                    if let Err(msg) = sanitize_disk_path(
                        raw,
                        &[
                            "log", "out", "fchk", "fch", "chk", "cub", "cube", "xtc", "trr", "dcd",
                            "gjf", "com", "inp", "mdp", "mforge", "zip", "xyz", "pdb", "mol2", "sdf", "gro",
                        ],
                    ) {
                        return err_response(400, msg);
                    }
                }
            }
            let mol = state.lock().unwrap_or_else(|e| e.into_inner()).bus.mol.clone();
            match provenance::export_provenance_bundle(&mol, &req_prov) {
                Ok(res) => json_response(200, &json!(res)),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/provenance/validate") => {
            let body = parse_json_body!(req);
            let target = body.get("bundle").unwrap_or(&body);
            let res = provenance::validate_provenance_bundle(target);
            if res.valid {
                json_response(200, &json!(res))
            } else {
                json_response(400, &json!(res))
            }
        }
        (Method::Get, "/api/engines/diagnose") => {
            let (paths, py) = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                (st.engine_paths.clone(), st.python_exe.clone())
            };
            let diagnostics = engines::diagnose_engines(&paths, py.as_deref());
            json_response(200, &json!({ "ok": true, "diagnostics": diagnostics }))
        }
        (Method::Post, "/api/engines/verify") => {
            let body = parse_json_body!(req);
            let Some(eng_id) = body["engine_id"].as_str().filter(|s| !s.trim().is_empty()) else {
                return err_response(400, "engine_id is required");
            };
            let (paths, py) = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                (st.engine_paths.clone(), st.python_exe.clone())
            };
            match engines::verify_single_engine(eng_id, &paths, py.as_deref()) {
                Some(diag) => json_response(200, &json!({ "ok": true, "diagnostic": diag })),
                None => err_response(404, format!("unknown engine_id: {eng_id}")),
            }
        }
        (Method::Post, "/api/ai/plan_workflow") => {
            let body = parse_json_body!(req);
            if let Err(msg) = require_object(&body) {
                return err_response(400, msg);
            }
            let query = match validated_text(&body, "query", MAX_QUERY_BYTES, true) {
                Ok(value) => value,
                Err(msg) => return err_response(400, msg),
            };
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            let proposal = workflow::plan_workflow_from_intent(
                &query,
                &st.hub,
                &st.engine_paths,
                st.python_exe.as_deref(),
            );
            json_response(200, &json!({ "ok": true, "proposal": proposal }))
        }
        (Method::Post, "/api/ai/eval") => {
            let body = parse_json_body!(req);
            if let Err(msg) = require_object(&body) {
                return err_response(400, msg);
            }
            let script = match validated_text(&body, "script", MAX_ROUTE_TEXT_BYTES, true) {
                Ok(value) => value,
                Err(msg) => return err_response(400, msg),
            };
            let max_ops = match body.get("max_operations") {
                None => None,
                Some(value) => match value.as_u64() {
                    Some(value) => Some(value),
                    None => return err_response(400, "max_operations must be an unsigned integer"),
                },
            };
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let mut mol = st.bus.mol.clone();
            match crate::eval_vm::eval_mol_script(&script, &mut mol, max_ops) {
                Ok(out) => {
                    st.bus.replace_document(mol);
                    let cur = &st.bus.mol;
                    json_response(
                        200,
                        &json!({
                            "ok": true,
                            "value": out.value,
                            "logs": out.logs,
                            "operations_cap": out.operations_cap,
                            "active_molecule": {
                                "name": cur.name,
                                "formula": molforge_core::summary::formula(cur),
                                "atom_count": cur.atoms.len(),
                                "bond_count": cur.bonds.len()
                            }
                        }),
                    )
                }
                Err(diag) => json_response(
                    422,
                    &json!({
                        "ok": false,
                        "diagnostic": diag.to_json()
                    }),
                ),
            }
        }
        (Method::Get, "/api/ai/doctor") => {
            json_response(200, &crate::doctor_report())
        }
        _ => err_response(404, format!("unknown endpoint: {path}")),
    }
}
