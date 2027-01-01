//! HTTP routes group: `analysis`.

#![allow(unused_imports, unused_variables)]

use crate::security::{
    mask_preferences, sanitize_disk_dir, sanitize_disk_path, sanitize_engine_override,
    validate_ai_base_url,
};
use crate::state::{
    bin_response, contrast_text, dispatch_analysis, err_response, format_calchem_json,
    hex_color, json_response, parse_vec3, read_energy_from_qc_file, AppState, HttpResponse,
};
use base64::Engine as _;
use molforge_core::commands::{CommandBus, EditCommand};
use molforge_core::engines;
use molforge_core::indigo_mlip;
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


pub fn handle(
    method: Method,
    path: &str,
    req: &mut Request,
    state: &Arc<Mutex<AppState>>,
) -> HttpResponse {
    match (method, path) {
        (Method::Get, "/api/analysis/catalog") => json_response(
            200,
            &json!({
                "items": [
                    { "id": "CORE-01", "category": "基础拓扑", "title": "紧束缚 pi-MO 轨道与能隙", "engine": "molforge-core", "state": "ready", "note": "纯 Rust Huckel pi-MO 求解器" },
                    { "id": "PROP-MPP", "category": "有机半导体表征", "title": "分子平面性 MPP / SDP 与离面偏离", "engine": "molforge-core", "state": "ready", "note": "纯 Rust 重原子最小二乘平面拟合（无需外部依赖）" },
                    { "id": "PROP-TORSION", "category": "有机半导体表征", "title": "拓扑核-翼锐角二面角、环面夹角与构象锁", "engine": "molforge-core", "state": "ready", "note": "纯 Rust 最大稠环主核、四路径锐角择优 (|D|<=90°) 与非共价弱锁识别" },
                    { "id": "MD-RDF", "category": "分子动力学", "title": "径向分布函数 RDF g(r) 实算", "engine": "molforge-core", "state": "ready", "note": "纯 Rust 成对距离分布与配位数积分 g(r)/N(r)" },
                    { "id": "QC-01", "category": "从头算量子化学", "title": "CalChem v0.3.0 纯 Rust HF/DFT SCF", "engine": "calchem", "state": if cfg!(feature = "calchem") { "ready" } else { "disabled" }, "note": "进程内 HF/B3LYP/PBE/PBE0/CAM-B3LYP/wB97X-D 单点能与偶极" },
                    { "id": "QC-02", "category": "从头算量子化学", "title": "CalChem 几何结构优化", "engine": "calchem", "state": if cfg!(feature = "calchem") { "ready" } else { "disabled" }, "note": "纯 Rust 解析梯度几何优化" },
                    { "id": "XTB-01", "category": "半经验量子化学", "title": "GFN2-xTB 结构优化", "engine": "xtb", "state": "external", "note": "调用本机 xtb 可执行程序" },
                    { "id": "WFN-12", "category": "波函数分析", "title": "Multiwfn NCI/RDG 弱相互作用散点", "engine": "multiwfn", "state": "external", "note": "坐标走 promolecular，.fchk 走波函数 NCI/RDG" },
                    { "id": "WFN-01", "category": "波函数分析", "title": "Multiwfn 定量分子表面静电势 ESP", "engine": "multiwfn", "state": "external", "note": "需选择 .fchk/.wfn/.molden，输出 Vs,min/max、MPI、面积与表面极值" },
                    { "id": "WFN-06", "category": "波函数分析", "title": "Multiwfn Mayer 键级分析", "engine": "multiwfn", "state": "external", "note": "需选择 .fchk/.wfn/.molden，输出真实 Mayer 键级表" },
                    { "id": "WFN-08", "category": "波函数分析", "title": "Multiwfn ADCH 原子电荷", "engine": "multiwfn", "state": "external", "note": "需选择 .fchk/.wfn/.molden，输出原子偶极校正 Hirshfeld 电荷" }
                ]
            }),
        ),
        (Method::Post, "/api/qc/tight_binding") => {
            let mol = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                st.bus.mol.clone()
            };
            match qc::run_tight_binding(&mol) {
                Ok(res) => json_response(200, &json!(res)),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/qc/parse_log") => {
            let body = parse_json_body!(req);
            let text = if let Some(t) = body["text"].as_str() {
                t.to_string()
            } else if let Some(p) = body["path"].as_str() {
                let safe_path = match sanitize_disk_path(
                    p,
                    &["log", "out", "fchk", "fch", "wfn", "wfx", "molden", "txt", "dat"],
                ) {
                    Ok(sp) => sp,
                    Err(e) => return err_response(400, e),
                };
                match std::fs::read(&safe_path) {
                    Ok(b) => io::decode_text_bytes(&b),
                    Err(e) => return err_response(400, e.to_string()),
                }
            } else {
                return err_response(400, "text or path required");
            };
            match qc::parse_qc_log(&text) {
                Ok(res) => json_response(200, &json!(res)),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/qc/export_input") => {
            let body = parse_json_body!(req);
            // 兼容前端 {kind} 与历史 {engine}
            let engine = body["engine"]
                .as_str()
                .or_else(|| body["kind"].as_str())
                .unwrap_or("gaussian");
            let method = body["method"].as_str().unwrap_or("B3LYP");
            let basis = body["basis"].as_str().unwrap_or("6-31G(d)");
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            let (charge, mult, _) = summary::resolve_spin_state(&st.bus.mol);
            let content = match engine.to_ascii_lowercase().as_str() {
                "orca" => io::write_orca_inp(&st.bus.mol, method, basis, charge, mult, true),
                "rest" => io::write_rest_ctrl(&st.bus.mol, method, basis, charge, mult),
                "xtb" => io::write_xtb_input(&st.bus.mol, method, charge, mult),
                "calchem" => io::write_calchem_input(&st.bus.mol, method, basis, charge, mult, true),
                "pyscf" => io::write_pyscf_script(&st.bus.mol, method, basis, charge, mult, true),
                "qchem" => io::write_qchem_inp(&st.bus.mol, method, basis, charge, mult, true),
                "cp2k" => io::write_cp2k_inp(&st.bus.mol, method, basis, charge, mult, true),
                "vasp" => io::write_poscar(&st.bus.mol),
                _ => io::write_gjf(&st.bus.mol, method, basis, charge, mult, true),
            };
            json_response(200, &json!({ "ok": true, "engine": engine, "content": content }))
        }
        (Method::Post, "/api/qc/run_calchem") => {
            let body = parse_json_body!(req);
            let method = body["method"].as_str().unwrap_or("HF").to_string();
            let basis = body["basis"].as_str().unwrap_or("STO-3G").to_string();
            // 兼容前端 {mode:"opt"|"sp"} 与历史 {optimize:bool}
            let optimize = body["optimize"]
                .as_bool()
                .unwrap_or_else(|| body["mode"].as_str() == Some("opt"));
            let (mol, charge, mult) = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                let (c, m, _) = summary::resolve_spin_state(&st.bus.mol);
                (st.bus.mol.clone(), c, m as usize)
            };
            match qc::run_calchem(&mol, &method, &basis, charge, mult, optimize) {
                Ok(res) => {
                    if let Some(new_pos) = &res.optimized_positions {
                        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = st.bus.execute(EditCommand::ApplyGeometry {
                            positions: new_pos.clone(),
                        });
                    }
                    json_response(200, &format_calchem_json(&res, optimize))
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/qc/reorganization_energy") => {
            let body = parse_json_body!(req);
            let resolve_e = |val_key: &str, path_key: &str| -> std::result::Result<f64, String> {
                if let Some(v) = body[val_key].as_f64() {
                    return Ok(v);
                }
                if let Some(p) = body[path_key].as_str().filter(|s| !s.trim().is_empty()) {
                    return read_energy_from_qc_file(p.trim());
                }
                Err(format!("缺少 {val_key}（Hartree 数值）或 {path_key}（.log 文件路径）"))
            };
            let (e_nn, e_ni, e_ii, e_in) = match (
                resolve_e("e_n_n", "path_n_n"),
                resolve_e("e_n_i", "path_n_i"),
                resolve_e("e_i_i", "path_i_i"),
                resolve_e("e_i_n", "path_i_n"),
            ) {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                (Err(e), _, _, _) | (_, Err(e), _, _) | (_, _, Err(e), _) | (_, _, _, Err(e)) => {
                    return err_response(400, e);
                }
            };
            const HARTREE_TO_EV: f64 = 27.211386245988;
            const HARTREE_TO_KCAL: f64 = 627.5094740631;
            let l1_ha = e_ni - e_nn;
            let l2_ha = e_in - e_ii;
            let ltot_ha = l1_ha + l2_ha;
            json_response(
                200,
                &json!({
                    "ok": true,
                    "carrier": body["carrier"].as_str().unwrap_or("hole"),
                    "e_n_n": e_nn,
                    "e_n_i": e_ni,
                    "e_i_i": e_ii,
                    "e_i_n": e_in,
                    "lambda1_hartree": l1_ha,
                    "lambda2_hartree": l2_ha,
                    "lambda_total_hartree": ltot_ha,
                    "lambda1_ev": l1_ha * HARTREE_TO_EV,
                    "lambda2_ev": l2_ha * HARTREE_TO_EV,
                    "lambda_total_ev": ltot_ha * HARTREE_TO_EV,
                    "lambda_total_mev": ltot_ha * HARTREE_TO_EV * 1000.0,
                    "lambda_total_kcal": ltot_ha * HARTREE_TO_KCAL,
                }),
            )
        }
        (Method::Post, "/api/qc/run_xtb") => {
            let body = parse_json_body!(req);
            // 兼容前端 {gfn_level, apply_geometry} 与历史 {method, optimize}
            let method = body["method"]
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("gfn{}", body["gfn_level"].as_i64().unwrap_or(2)));
            let optimize = body["optimize"]
                .as_bool()
                .or_else(|| body["apply_geometry"].as_bool())
                .unwrap_or(true);
            let (mol, charge, mult, paths) = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                let (c, m, _) = summary::resolve_spin_state(&st.bus.mol);
                (st.bus.mol.clone(), c, m, st.engine_paths.clone())
            };
            let uhf = mult.saturating_sub(1);
            match engines::run_xtb_native(&mol, &method, optimize, charge, uhf, &paths) {
                Ok(out) => {
                    if let Some(opt_xyz) = &out.optimized_xyz {
                        if let Ok(opt_mol) = io::parse_xyz(opt_xyz, &mol.name) {
                            let pairs: Vec<(u32, [f64; 3])> = mol
                                .atoms
                                .iter()
                                .zip(opt_mol.atoms.iter())
                                .map(|(orig, opt_a)| (orig.id, opt_a.pos))
                                .collect();
                            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                            let _ = st.bus.execute(EditCommand::ApplyGeometry { positions: pairs });
                        }
                    }
                    // 与前端契约对齐：ok 由真实退出码+能量解析决定，失败诚实 error
                    let ok = out.exit_code == 0 && !out.timed_out && out.energy_hartree.is_some();
                    let tail: String = out
                        .stdout
                        .lines()
                        .rev()
                        .take(20)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join("\n");
                    let message = if ok {
                        format!(
                            "GFN-xTB 实算完成：E = {:.6} Hartree{}",
                            out.energy_hartree.unwrap_or(0.0),
                            match out.converged {
                                Some(true) => "，几何已收敛",
                                Some(false) => "，几何未完全收敛",
                                None => "",
                            }
                        )
                    } else if out.timed_out {
                        "xtb 超时被护栏终止，未产出能量".to_string()
                    } else {
                        format!("xtb 退出码 {}，未解析到总能量", out.exit_code)
                    };
                    json_response(
                        200,
                        &json!({
                            "ok": ok,
                            "engine": out.engine,
                            "energy_hartree": out.energy_hartree,
                            "converged": out.converged,
                            "timed_out": out.timed_out,
                            "exit_code": out.exit_code,
                            "workdir": out.workdir,
                            "message": message,
                            "error": if ok { serde_json::Value::Null } else { json!(message) },
                            "stdout_tail": tail,
                        }),
                    )
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/qc/run_external") => {
            let body = parse_json_body!(req);
            let engine = body["engine"].as_str().unwrap_or("orca").to_ascii_lowercase();
            let keywords = body["keywords"].as_str().unwrap_or("");
            let method = body["method"].as_str().unwrap_or("B3LYP");
            let basis = body["basis"].as_str().unwrap_or("def2-SVP");
            let optimize = body["optimize"].as_bool().unwrap_or(false);
            let workdir = body["workdir"].as_str().map(|s| s.to_string());
            let (mol, paths) = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                (st.bus.mol.clone(), st.engine_paths.clone())
            };
            // 真实 spawn 外部引擎（带 600s 超时护栏），绝不返回假 completed
            match engines::run_external_native(
                &mol,
                &engine,
                keywords,
                method,
                basis,
                optimize,
                workdir.as_deref(),
                &paths,
            ) {
                Ok(out) => {
                    let status = if out.timed_out {
                        "timeout"
                    } else if out.exit_code == 0 {
                        "completed"
                    } else {
                        "failed"
                    };
                    let tail: String = out
                        .stdout
                        .lines()
                        .rev()
                        .take(20)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join("\n");
                    json_response(200, &json!({
                        "ok": out.exit_code == 0 && !out.timed_out,
                        "status": status,
                        "engine": out.engine,
                        "command": format!("{} {}", engine, keywords),
                        "workdir": out.workdir,
                        "exit_code": out.exit_code,
                        "energy_hartree": out.energy_hartree,
                        "timed_out": out.timed_out,
                        "stdout_tail": tail,
                    }))
                }
                Err(e) => json_response(200, &json!({
                    "ok": false,
                    "status": "engine_not_found",
                    "engine": engine,
                    "command": "",
                    "workdir": workdir.unwrap_or_default(),
                    "stdout_tail": e.to_string(),
                })),
            }
        }
        (Method::Post, "/api/md/generate_gromacs") => {
            let body = parse_json_body!(req);
            let nsteps = body["nsteps_md"]
                .as_u64()
                .or_else(|| body["nsteps"].as_u64())
                .unwrap_or(50000);
            let dt = body["dt_ps"]
                .as_f64()
                .or_else(|| body["dt"].as_f64())
                .unwrap_or(0.002);
            let temp_k = body["temp_k"].as_f64().unwrap_or(300.0);
            let minim_mdp = "; MolForge Studio Energy Minimization\nintegrator  = steep\nemtol       = 1000.0\nemstep      = 0.01\nnsteps      = 50000\n".to_string();
            let nvt_mdp = engines::generate_gromacs_mdp("nvt", 50000, dt, temp_k);
            let npt_mdp = engines::generate_gromacs_mdp("npt", 50000, dt, temp_k);
            let md_mdp = engines::generate_gromacs_mdp("npt", nsteps, dt, temp_k);
            let gmx_path = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                engines::find_engine_path("gromacs", &st.engine_paths)
                    .map(|p| p.display().to_string())
            };
            let gmx_bin = gmx_path.as_deref().unwrap_or("gmx");
            let run_sh = format!(
                "#!/bin/bash\nset -e\nGMX=\"{gmx_bin}\"\n$GMX grompp -f minim.mdp -c system.gro -p topol.top -o em.tpr\n$GMX mdrun -v -deffnm em\n$GMX grompp -f nvt.mdp -c em.gro -p topol.top -o nvt.tpr\n$GMX mdrun -v -deffnm nvt\n$GMX grompp -f npt.mdp -c nvt.gro -p topol.top -o npt.tpr\n$GMX mdrun -v -deffnm npt\n$GMX grompp -f md.mdp -c npt.gro -p topol.top -o md.tpr\n$GMX mdrun -v -deffnm md\n"
            );
            json_response(
                200,
                &json!({
                    "ok": true,
                    "mdp": md_mdp,
                    "gmx_available": gmx_path.is_some(),
                    "gmx_path": gmx_path,
                    "files": {
                        "minim.mdp": minim_mdp,
                        "nvt.mdp": nvt_mdp,
                        "npt.mdp": npt_mdp,
                        "md.mdp": md_mdp,
                        "run_gmx.sh": run_sh,
                    }
                }),
            )
        }
        (Method::Post, "/api/analysis/run") => {
            let body = parse_json_body!(req);
            let analysis_id = body["analysis_id"].as_str().unwrap_or("CORE-01");
            let input_file = body["input_file"].as_str();
            let (mol, paths) = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                (st.bus.mol.clone(), st.engine_paths.clone())
            };
            match dispatch_analysis(&mol, analysis_id, input_file, &paths) {
                Ok((_, payload)) => json_response(200, &payload),
                Err(e) => err_response(400, e),
            }
        }
        (Method::Post, "/api/analysis/run_multiwfn") => {
            let body = parse_json_body!(req);
            let analysis_id = body["analysis_id"].as_str().unwrap_or("WFN-01");
            let input_file = body["input_file"].as_str();
            let (mol, paths) = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                (st.bus.mol.clone(), st.engine_paths.clone())
            };
            match engines::run_multiwfn_native(&mol, analysis_id, input_file, &paths) {
                Ok(res) => json_response(200, &json!(res)),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/geometry/orient") => {
            let body = parse_json_body!(req);
            let apply = body["apply"].as_bool().unwrap_or(false);
            let mol_snap = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                st.bus.mol.clone()
            };
            match topology::compute_core_first_orientation(&mol_snap) {
                Ok(ori) => {
                    let doc = if apply {
                        let positions: Vec<(u32, [f64; 3])> = mol_snap
                            .atoms
                            .iter()
                            .enumerate()
                            .filter_map(|(i, a)| ori.aligned_positions.get(i).map(|&p| (a.id, p)))
                            .collect();
                        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = st.bus.execute(EditCommand::ApplyGeometry { positions });
                        for (i, a) in st.bus.mol.atoms.iter_mut().enumerate() {
                            if let Some(&p) = ori.aligned_positions.get(i) {
                                a.pos2 = [p[0], p[1]];
                            }
                        }
                        Some(st.doc_summary())
                    } else {
                        None
                    };
                    json_response(
                        200,
                        &json!({
                            "ok": true,
                            "orientation": ori,
                            "document": doc,
                        }),
                    )
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/geometry/align_batch") => {
            let body = parse_json_body!(req);
            let Some(ref_path) = body["reference_path"].as_str().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                return err_response(400, "reference_path is required");
            };
            let target_paths: Vec<String> = body["target_paths"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.trim().to_string())).collect())
                .unwrap_or_default();
            if target_paths.is_empty() {
                return err_response(400, "target_paths must be non-empty");
            }
            let allow_halogen_swap = body["allow_halogen_swap"].as_bool().unwrap_or(true);

            let safe_ref = match sanitize_disk_path(
                ref_path,
                &["xyz", "pdb", "ent", "mol", "sdf", "cif", "mol2", "gjf", "fchk", "fch", "mforge"],
            ) {
                Ok(sp) => sp,
                Err(e) => return err_response(400, e),
            };
            let ref_bytes = match std::fs::read(&safe_ref) {
                Ok(b) => b,
                Err(e) => return err_response(400, format!("failed to read reference '{}': {e}", safe_ref.display())),
            };
            let ref_mol = match io::open_by_extension(&safe_ref.to_string_lossy(), &ref_bytes) {
                Ok(m) => m,
                Err(e) => return err_response(400, e.to_string()),
            };
            let ref_ori = match topology::compute_core_first_orientation(&ref_mol) {
                Ok(o) => o,
                Err(e) => return err_response(400, e.to_string()),
            };

            let mut results = Vec::with_capacity(target_paths.len());
            for tp in &target_paths {
                let safe_tp = match sanitize_disk_path(
                    tp,
                    &["xyz", "pdb", "ent", "mol", "sdf", "cif", "mol2", "gjf", "fchk", "fch", "mforge"],
                ) {
                    Ok(sp) => sp,
                    Err(e) => {
                        results.push(json!({ "path": tp, "ok": false, "error": e }));
                        continue;
                    }
                };
                let bytes = match std::fs::read(&safe_tp) {
                    Ok(b) => b,
                    Err(e) => {
                        results.push(json!({ "path": tp, "ok": false, "error": e.to_string() }));
                        continue;
                    }
                };
                let mut mol = match io::open_by_extension(tp, &bytes) {
                    Ok(m) => m,
                    Err(e) => {
                        results.push(json!({ "path": tp, "ok": false, "error": e.to_string() }));
                        continue;
                    }
                };
                match topology::align_molecule_to_reference(&ref_mol, &mol, allow_halogen_swap) {
                    Ok(al) => {
                        for (idx, p) in al.aligned_positions.iter().enumerate() {
                            let s = [
                                p[0] - ref_ori.center_angstrom[0],
                                p[1] - ref_ori.center_angstrom[1],
                                p[2] - ref_ori.center_angstrom[2],
                            ];
                            let r = &ref_ori.rotation_3x3;
                            let rp = [
                                r[0][0] * s[0] + r[0][1] * s[1] + r[0][2] * s[2],
                                r[1][0] * s[0] + r[1][1] * s[1] + r[1][2] * s[2],
                                r[2][0] * s[0] + r[2][1] * s[1] + r[2][2] * s[2],
                            ];
                            mol.atoms[idx].pos = rp;
                            mol.atoms[idx].pos2 = [rp[0], rp[1]];
                        }
                        let planarity = summary::compute_planarity(&mol).ok();
                        let torsions = topology::compute_torsions(&mol).ok();
                        results.push(json!({
                            "path": tp,
                            "name": mol.name,
                            "ok": true,
                            "method": al.method,
                            "matched_count": al.matched_count,
                            "used_core_count": al.used_core_count,
                            "rmsd_angstrom": al.rmsd_angstrom,
                            "max_residual_angstrom": al.max_residual_angstrom,
                            "mpp_angstrom": planarity.as_ref().map(|p| p.mpp_angstrom),
                            "sdp_angstrom": planarity.as_ref().map(|p| p.sdp_angstrom),
                            "primary_torsion_deg": torsions.as_ref().and_then(|t| t.torsions.first().map(|x| x.angle)),
                            "torsions": torsions.map(|t| t.torsions),
                        }));
                    }
                    Err(e) => {
                        results.push(json!({ "path": tp, "ok": false, "error": e.to_string() }));
                    }
                }
            }
            json_response(
                200,
                &json!({
                    "ok": true,
                    "reference_name": ref_mol.name,
                    "reference_axis": ref_ori.axis_used,
                    "core_atoms": ref_ori.core_atoms,
                    "items": results,
                }),
            )
        }
        (Method::Post, "/api/chemistry/validate") => {
            let mut mol = state.lock().unwrap_or_else(|e| e.into_inner()).bus.mol.clone();
            let validation = chemistry::validate_chemistry(&mol);
            let aromaticity = chemistry::perceive_aromaticity(&mut mol);
            let stereocenters = chemistry::perceive_stereocenters(&mol);
            let sync = chemistry::check_2d_3d_consistency(&mol);
            json_response(
                200,
                &json!({
                    "ok": true,
                    "validation": validation,
                    "aromaticity": aromaticity,
                    "stereocenters": stereocenters,
                    "sync_2d_3d": sync,
                }),
            )
        }
        (Method::Get, "/api/qc/mlip/status") => {
            let paths = state.lock().unwrap_or_else(|e| e.into_inner()).engine_paths.clone();
            let py = python_worker::discover_python();
            let caps = indigo_mlip::probe_mlip_capabilities(py.as_deref(), &paths);
            json_response(200, &caps)
        }
        (Method::Post, "/api/qc/run_mlip") => {
            let body = parse_json_body!(req);
            let engine = body["engine"].as_str().unwrap_or("gfnff").to_string();
            let fmax = body["fmax"].as_f64().unwrap_or(0.05);
            let max_steps = body["max_steps"].as_u64().unwrap_or(200).clamp(1, 5000) as usize;
            let apply_geometry = body["apply_geometry"].as_bool().unwrap_or(true);
            let (mol, charge, mult, paths) = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                let (c, m, _) = summary::resolve_spin_state(&st.bus.mol);
                (st.bus.mol.clone(), c, m, st.engine_paths.clone())
            };
            let py = python_worker::discover_python();
            match indigo_mlip::run_mlip_optimize(
                py.as_deref(),
                &mol,
                &engine,
                fmax,
                max_steps,
                charge,
                mult as usize,
                &paths,
            ) {
                Ok(res) => {
                    if apply_geometry && res.positions.len() == mol.atoms.len() {
                        let pairs: Vec<(u32, [f64; 3])> = mol
                            .atoms
                            .iter()
                            .zip(res.positions.iter())
                            .map(|(a, &pos)| (a.id, pos))
                            .collect();
                        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = st.bus.execute(EditCommand::ApplyGeometry { positions: pairs });
                    }
                    json_response(200, &json!(res))
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/chemistry/indigo_kekule") => {
            let body = parse_json_body!(req);
            let smiles = body["smiles"].as_str().unwrap_or("");
            if smiles.trim().is_empty() {
                return err_response(400, "smiles required");
            }
            let py = python_worker::discover_python();
            match indigo_mlip::run_indigo_kekule(py.as_deref(), smiles) {
                Ok(v) => json_response(200, &v),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/chemistry/guardrails") => {
            let body = parse_json_body!(req);
            let py = python_worker::discover_python();
            match indigo_mlip::run_guardrails(py.as_deref(), &body) {
                Ok(v) => json_response(200, &v),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Get, "/api/scaffolds") => {
            let items = indigo_mlip::list_scaffolds(None, None);
            json_response(200, &json!({ "ok": true, "count": items.len(), "items": items }))
        }
        (Method::Post, "/api/scaffolds/mutate") => {
            let body = parse_json_body!(req);
            let scaffold_id = body["scaffold_id"].as_str().unwrap_or("");
            if scaffold_id.trim().is_empty() {
                return err_response(400, "scaffold_id required");
            }
            let mut swaps = std::collections::HashMap::new();
            if let Some(obj) = body["atom_swaps"].as_object() {
                for (k, v) in obj {
                    if let Some(vs) = v.as_str() {
                        swaps.insert(k.clone(), vs.to_string());
                    }
                }
            }
            let py = python_worker::discover_python();
            match indigo_mlip::mutate_scaffold(py.as_deref(), scaffold_id, &swaps) {
                Ok(v) => json_response(200, &v),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/polymer/build") => {
            let body = parse_json_body!(req);
            let py = python_worker::discover_python();
            match indigo_mlip::build_polymer_oligomer(py.as_deref(), &body) {
                Ok(v) => json_response(200, &v),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/chemistry/lint_2d") => {
            let body = parse_json_body!(req);
            let allowlist: Vec<String> = body["allowlist"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            let report = molforge_core::linter::lint_molecule(&st.bus.mol, &allowlist);
            json_response(200, &json!(report))
        }
        (Method::Post, "/api/edit/declash_2d") => {
            let body = parse_json_body!(req);
            let max_passes = body["max_passes"].as_u64().unwrap_or(5).clamp(1, 10) as usize;
            let apply = body["apply"].as_bool().unwrap_or(true);
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let res = molforge_core::layout2d::declash_aliphatic_only_2d(&st.bus.mol, max_passes);
            if apply && res.moved_atoms > 0 {
                let _ = st.bus.execute(EditCommand::ApplyPositions2D {
                    positions: res.positions.clone(),
                    label: "DeClashAliphatic2D",
                });
            }
            json_response(
                200,
                &json!({
                    "ok": true,
                    "clashes_before": res.clashes_before,
                    "clashes_after": res.clashes_after,
                    "moved_atoms": res.moved_atoms,
                    "locked_atoms": res.locked_atoms,
                    "rotations_applied": res.rotations_applied,
                    "median_bond_len": res.median_bond_len,
                    "document": st.doc_summary(),
                }),
            )
        }
        (Method::Post, "/api/edit/align_conformation_locks") => {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let res = molforge_core::layout2d::align_conformation_locks_2d(&st.bus.mol);
            if res.flips_applied > 0 {
                let _ = st.bus.execute(EditCommand::ApplyPositions2D {
                    positions: res.positions.clone(),
                    label: "AlignConformationLocks2D",
                });
            }
            json_response(
                200,
                &json!({
                    "ok": true,
                    "flips_applied": res.flips_applied,
                    "pairs_aligned": res.pairs_aligned,
                    "document": st.doc_summary(),
                }),
            )
        }
        (Method::Post, "/api/edit/lint_fix") => {
            let body = parse_json_body!(req);
            let action = body["action"].as_str().unwrap_or("");
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match action {
                "declash_aliphatic" => {
                    let res = molforge_core::layout2d::declash_aliphatic_only_2d(&st.bus.mol, 6);
                    if res.moved_atoms > 0 {
                        let _ = st.bus.execute(EditCommand::ApplyPositions2D {
                            positions: res.positions.clone(),
                            label: "DeClashAliphatic2D",
                        });
                    }
                    json_response(200, &json!({ "ok": true, "fixed": res.clashes_before.saturating_sub(res.clashes_after), "document": st.doc_summary() }))
                }
                "align_conformation_locks" => {
                    let res = molforge_core::layout2d::align_conformation_locks_2d(&st.bus.mol);
                    if res.flips_applied > 0 {
                        let _ = st.bus.execute(EditCommand::ApplyPositions2D {
                            positions: res.positions.clone(),
                            label: "AlignConformationLocks2D",
                        });
                    }
                    json_response(200, &json!({ "ok": true, "fixed": res.flips_applied, "document": st.doc_summary() }))
                }
                "swap_3halo_to_4halo" => {
                    let mut cloned = st.bus.mol.clone();
                    let fixed = molforge_core::linter::fix_pendant_3halo_positions(&mut cloned);
                    if fixed > 0 {
                        st.bus.replace_document(cloned);
                    }
                    json_response(200, &json!({ "ok": true, "fixed": fixed, "document": st.doc_summary() }))
                }
                _ => err_response(400, format!("unknown lint fix action '{action}'")),
            }
        }
        (Method::Get, "/api/polymer/monomer_slots") => {
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            json_response(200, &st.monomer_slots_json())
        }
        (Method::Post, "/api/polymer/stash_monomer") => {
            let body = parse_json_body!(req);
            let slot = body["slot"].as_str().unwrap_or("A").trim().to_ascii_uppercase();
            let slot_idx = match slot.as_str() {
                "A" => 0usize,
                "B" => 1usize,
                _ => return err_response(400, "slot must be 'A' or 'B'"),
            };
            if body["clear"].as_bool().unwrap_or(false) {
                let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                st.monomer_slots[slot_idx] = None;
                return json_response(200, &st.monomer_slots_json());
            }
            let smiles_opt = body["smiles"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let custom_name = body["name"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let mol = if let Some(smi) = smiles_opt {
                let py = state.lock().unwrap_or_else(|e| e.into_inner()).python_exe.clone();
                let mut built = match python_worker::build_smiles_optional(py.as_deref(), smi) {
                    Ok(m) => m,
                    Err(e) => return err_response(400, e.to_string()),
                };
                if let Some(nm) = custom_name {
                    built.name = nm.to_string();
                } else {
                    built.name = format!("Monomer_{slot}");
                }
                built
            } else {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                let mut snap = st.bus.mol.clone();
                if snap.atoms.is_empty() {
                    return err_response(400, "当前画布为空，无法捕获单体");
                }
                if let Some(nm) = custom_name {
                    snap.name = nm.to_string();
                }
                snap
            };
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            st.monomer_slots[slot_idx] = Some(mol);
            json_response(200, &st.monomer_slots_json())
        }
        (Method::Post, "/api/polymer/assemble_2d") => {
            let body = parse_json_body!(req);
            let ratio_a = body["ratio_a"].as_u64().unwrap_or(4) as usize;
            let ratio_b = body["ratio_b"].as_u64().unwrap_or(0) as usize;
            let add_bracket = body["add_bracket"].as_bool().unwrap_or(true);
            let use_stashed_a = body["use_stashed_a"].as_bool().unwrap_or(false);
            let plan = match molforge_core::polymer::plan_copolymer_ratio(ratio_a, ratio_b) {
                Ok(p) => p,
                Err(e) => return err_response(400, e.to_string()),
            };
            let inline_b_smiles = body["monomer_b_smiles"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let built_inline_b = if ratio_b > 0 {
                if let Some(smi) = inline_b_smiles {
                    let py = state.lock().unwrap_or_else(|e| e.into_inner()).python_exe.clone();
                    match python_worker::build_smiles_optional(py.as_deref(), smi) {
                        Ok(mut m) => {
                            m.name = body["monomer_b_name"]
                                .as_str()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .unwrap_or("Monomer_B")
                                .to_string();
                            Some(m)
                        }
                        Err(e) => return err_response(400, format!("Monomer B SMILES 解析失败: {e}")),
                    }
                } else {
                    None
                }
            } else {
                None
            };

            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref b_mol) = built_inline_b {
                st.monomer_slots[1] = Some(b_mol.clone());
            }
            let mono_a = if use_stashed_a {
                st.monomer_slots[0].clone().unwrap_or_else(|| st.bus.mol.clone())
            } else {
                st.bus.mol.clone()
            };
            let mono_b = if ratio_b > 0 {
                built_inline_b.or_else(|| st.monomer_slots[1].clone())
            } else {
                None
            };
            if ratio_b > 0 && mono_b.is_none() {
                return err_response(
                    400,
                    "共聚模式 (单元 B 比例 > 0) 需要先捕获画布或输入 SMILES 设置单体 B (Monomer B)",
                );
            }
            match molforge_core::polymer::assemble_polymer_2d(&mono_a, mono_b.as_ref(), &plan, add_bracket) {
                Ok((poly, cons)) => {
                    st.bus.replace_document(poly);
                    json_response(
                        200,
                        &json!({
                            "ok": true,
                            "plan": plan,
                            "conservation": cons,
                            "document": st.doc_summary(),
                        }),
                    )
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/polymer/swap_regioisomer") => {
            let body = parse_json_body!(req);
            let (Some(a), Some(b)) = (body["atom_a"].as_u64(), body["atom_b"].as_u64()) else {
                return err_response(400, "atom_a and atom_b required");
            };
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match molforge_core::polymer::swap_regioisomer_atoms(&st.bus.mol, a as u32, b as u32) {
                Ok(alt) => {
                    st.bus.replace_document(alt);
                    json_response(200, &json!({ "ok": true, "document": st.doc_summary() }))
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/export/ssot_bundle") => {
            let body = parse_json_body!(req);
            let Some(dir) = body["out_dir"].as_str() else {
                return err_response(400, "out_dir required");
            };
            let role = body["role"].as_str().unwrap_or("molecule");
            let source_note = body["source_note"].as_str().unwrap_or("MolForge Studio");
            let svg = body["svg"].as_str();
            let out_path = match sanitize_disk_dir(dir) {
                Ok(p) => p,
                Err(e) => return err_response(400, e),
            };
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            match molforge_core::ssot_export::export_ssot_folder(&st.bus.mol, &out_path, role, source_note, svg) {
                Ok(res) => json_response(200, &json!({ "ok": true, "result": res })),
                Err(e) => err_response(500, e.to_string()),
            }
        }
        (Method::Post, "/api/sync/cdxml_reverse") => {
            let body = parse_json_body!(req);
            let Some(p) = body["path"].as_str() else {
                return err_response(400, "path required");
            };
            let recursive = body["recursive"].as_bool().unwrap_or(true);
            let candidate_dir = sanitize_disk_dir(p).ok();
            if let Some(ref dir_path) = candidate_dir {
                if dir_path.is_dir() {
                    return match molforge_core::ssot_export::reverse_sync_cdxml_directory(dir_path, recursive) {
                        Ok(list) => json_response(
                            200,
                            &json!({
                                "ok": true,
                                "mode": "directory",
                                "count": list.len(),
                                "result": list.first(),
                                "results": list,
                            }),
                        ),
                        Err(e) => err_response(400, e.to_string()),
                    };
                }
            }
            let safe_path = match sanitize_disk_path(p, &["cdxml"]) {
                Ok(sp) => sp,
                Err(e) => return err_response(400, e),
            };
            match molforge_core::ssot_export::reverse_sync_from_cdxml(&safe_path) {
                Ok(res) => json_response(
                    200,
                    &json!({
                        "ok": true,
                        "mode": "file",
                        "count": 1,
                        "result": res,
                        "results": [res],
                    }),
                ),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/export/ooxml_xlsx") => {
            let body = parse_json_body!(req);
            let source_dir_opt = body["source_dir"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let out_path_opt = body["out_path"].as_str().map(str::trim).filter(|s| !s.is_empty());

            let built = if let Some(sdir) = source_dir_opt {
                let safe_dir = match sanitize_disk_dir(sdir) {
                    Ok(d) => d,
                    Err(e) => return err_response(400, e),
                };
                molforge_core::ssot_export::export_ssot_directory_to_dedup_xlsx(&safe_dir)
            } else if let Some(arr) = body["rows"].as_array() {
                let headers: Vec<String> = body["headers"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                    .unwrap_or_else(|| vec!["Name".into(), "Formula".into(), "MW (Da)".into(), "Structure".into()]);
                let img_col = body["image_col_idx"]
                    .as_u64()
                    .map(|v| v as usize)
                    .unwrap_or_else(|| headers.len().saturating_sub(1));
                let mut rows = Vec::with_capacity(arr.len());
                for item in arr {
                    let cells: Vec<String> = item["cells"]
                        .as_array()
                        .map(|c| c.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect())
                        .unwrap_or_default();
                    let image_png = if let Some(b64) = item["image_png_base64"].as_str().filter(|s| !s.is_empty()) {
                        base64::engine::general_purpose::STANDARD.decode(b64).ok()
                    } else if let Some(ip) = item["image_path"].as_str().filter(|s| !s.is_empty()) {
                        sanitize_disk_path(ip, &["png"]).ok().and_then(|sp| std::fs::read(sp).ok())
                    } else {
                        None
                    };
                    rows.push(molforge_core::ssot_export::XlsxImageRow { cells, image_png });
                }
                molforge_core::ssot_export::build_dedup_xlsx(&headers, &rows, img_col)
            } else {
                let mol = state.lock().unwrap_or_else(|e| e.into_inner()).bus.mol.clone();
                let lint = molforge_core::linter::lint_molecule(&mol, &[]);
                let headers = vec![
                    "Name".into(),
                    "Formula".into(),
                    "MW (Da)".into(),
                    "Atoms".into(),
                    "Bonds".into(),
                    "Lint".into(),
                    "Clashes".into(),
                ];
                let rows = vec![molforge_core::ssot_export::XlsxImageRow {
                    cells: vec![
                        mol.name.clone(),
                        summary::formula(&mol),
                        format!("{:.3}", summary::molecular_weight(&mol)),
                        mol.atoms.len().to_string(),
                        mol.bonds.len().to_string(),
                        if lint.ok { "PASS".into() } else { "WARN".into() },
                        lint.clash_count.to_string(),
                    ],
                    image_png: None,
                }];
                molforge_core::ssot_export::build_dedup_xlsx(&headers, &rows, 6)
            };

            let (bytes, stats) = match built {
                Ok(pair) => pair,
                Err(e) => return err_response(400, e.to_string()),
            };

            let mut saved_path: Option<String> = None;
            if let Some(op) = out_path_opt {
                let safe_out = match sanitize_disk_path(op, &["xlsx"]) {
                    Ok(p) => p,
                    Err(e) => return err_response(400, e),
                };
                if let Some(parent) = safe_out.parent() {
                    if let Err(e) = std::fs::create_dir_all(parent) {
                        return err_response(500, format!("create output dir failed: {e}"));
                    }
                }
                if let Err(e) = std::fs::write(&safe_out, &bytes) {
                    return err_response(500, format!("write xlsx failed: {e}"));
                }
                saved_path = Some(safe_out.to_string_lossy().to_string());
            }

            let include_b64 = body["include_base64"].as_bool().unwrap_or(bytes.len() <= 16 * 1024 * 1024);
            let b64 = if include_b64 {
                Some(base64::engine::general_purpose::STANDARD.encode(&bytes))
            } else {
                None
            };
            json_response(
                200,
                &json!({
                    "ok": true,
                    "out_path": saved_path,
                    "stats": stats,
                    "base64": b64,
                }),
            )
        }
        (Method::Post, "/api/opv/export_molecule") => {
            let body = parse_json_body!(req);
            let role = body["role"].as_str().unwrap_or("acceptor");
            let smiles = body["smiles"].as_str().unwrap_or("");
            let repeat_unit_smiles = body["repeat_unit_smiles"].as_str().map(String::from);
            let polymer_class = body["polymer_class"].as_str().map(String::from);
            let unit2_smiles = body["unit2_smiles"].as_str().map(String::from);
            let unit1_mol_frac = body["unit1_mol_frac"].as_f64();
            let embed_xyz = body["embed_xyz"].as_bool().unwrap_or(true);
            let source = molforge_core::opv_ecosystem::OpvSourceMeta {
                doi: body["doi"].as_str().unwrap_or("").to_string(),
                title: body["title"].as_str().unwrap_or("").to_string(),
                extraction_method: body["extraction_method"]
                    .as_str()
                    .unwrap_or("molforge_studio")
                    .to_string(),
                confidence: body["confidence"].as_f64().unwrap_or(1.0),
            };
            let metrics = molforge_core::opv_ecosystem::OpvDeviceMetrics {
                blend_partner: body["blend_partner"].as_str().filter(|s| !s.trim().is_empty()).map(String::from),
                pce_pct: body["pce_pct"].as_f64(),
                voc_v: body["voc_v"].as_f64(),
                jsc_ma_cm2: body["jsc_ma_cm2"].as_f64(),
                ff_pct: body["ff_pct"].as_f64(),
            };
            let Ok(st) = state.lock() else {
                return err_response(500, "state lock poisoned");
            };
            let contract = molforge_core::opv_ecosystem::export_opv_molecule_v1(
                &st.bus.mol,
                role,
                smiles,
                repeat_unit_smiles,
                polymer_class,
                unit2_smiles,
                unit1_mol_frac,
                source,
                metrics,
                embed_xyz,
            );
            drop(st);
            let mut saved_path: Option<String> = None;
            if let Some(op) = body["out_path"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                let safe_p = match sanitize_disk_path(op, &["json"]) {
                    Ok(p) => p,
                    Err(e) => return err_response(400, e),
                };
                if let Some(parent) = safe_p.parent() {
                    if let Err(e) = std::fs::create_dir_all(parent) {
                        return err_response(500, format!("create dir failed: {e}"));
                    }
                }
                let bytes = match serde_json::to_vec_pretty(&contract) {
                    Ok(b) => b,
                    Err(e) => return err_response(500, e.to_string()),
                };
                if let Err(e) = std::fs::write(&safe_p, bytes) {
                    return err_response(500, format!("write opv.molecule.v1 failed: {e}"));
                }
                saved_path = Some(safe_p.to_string_lossy().to_string());
            }
            json_response(
                200,
                &json!({
                    "ok": true,
                    "out_path": saved_path,
                    "contract": contract,
                }),
            )
        }
        (Method::Post, "/api/opv/import_molecule") => {
            let body = parse_json_body!(req);
            let apply = body["apply"].as_bool().unwrap_or(true);
            let contract: molforge_core::opv_ecosystem::OpvMoleculeV1 =
                if let Some(p) = body["path"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    let safe_p = match sanitize_disk_path(p, &["json"]) {
                        Ok(sp) => sp,
                        Err(e) => return err_response(400, e),
                    };
                    let raw = match std::fs::read_to_string(&safe_p) {
                        Ok(s) => s,
                        Err(e) => return err_response(400, format!("read json failed: {e}")),
                    };
                    match serde_json::from_str(&raw) {
                        Ok(c) => c,
                        Err(e) => return err_response(400, format!("invalid opv.molecule.v1 json: {e}")),
                    }
                } else {
                    let src_val = if body.get("contract").is_some() {
                        body["contract"].clone()
                    } else {
                        body.clone()
                    };
                    match serde_json::from_value(src_val) {
                        Ok(c) => c,
                        Err(e) => return err_response(400, format!("invalid opv.molecule.v1 payload: {e}")),
                    }
                };
            let py_exe = match state.lock() {
                Ok(st) => st.python_exe.clone(),
                Err(_) => return err_response(500, "state lock poisoned"),
            };
            match molforge_core::opv_ecosystem::import_opv_molecule_v1(&contract, py_exe.as_deref()) {
                Ok((mol, report)) => {
                    let Ok(mut st) = state.lock() else {
                        return err_response(500, "state lock poisoned");
                    };
                    if apply {
                        st.bus.replace_document(mol);
                    }
                    json_response(
                        200,
                        &json!({
                            "ok": true,
                            "applied": apply,
                            "report": report,
                            "document": st.doc_summary(),
                        }),
                    )
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/ocsr_extract") => {
            let body = parse_json_body!(req);
            let apply = body["apply"].as_bool().unwrap_or(false);
            let image_path = if let Some(ip) = body["image_path"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                match sanitize_disk_path(ip, &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "pdf"]) {
                    Ok(p) => Some(p),
                    Err(e) => return err_response(400, e),
                }
            } else {
                None
            };
            let hint_name = body["hint_name"].as_str();
            let manual_smiles = body["manual_smiles"].as_str();
            let role = body["role"].as_str().unwrap_or("acceptor");
            let doi = body["doi"].as_str().unwrap_or("");
            let blend_partner = body["blend_partner"].as_str().filter(|s| !s.trim().is_empty()).map(String::from);
            let pce_pct = body["pce_pct"].as_f64();
            let (py_exe, paths) = match state.lock() {
                Ok(st) => (st.python_exe.clone(), st.engine_paths.clone()),
                Err(_) => return err_response(500, "state lock poisoned"),
            };
            match molforge_core::opv_ecosystem::extract_literature_structure(
                image_path.as_deref(),
                hint_name,
                manual_smiles,
                role,
                doi,
                blend_partner,
                pce_pct,
                py_exe.as_deref(),
                &paths,
            ) {
                Ok((mol, mut report)) => {
                    if let Some(ru) = body["repeat_unit_smiles"].as_str().filter(|s| !s.trim().is_empty()) {
                        report.contract.molecule.repeat_unit_smiles = Some(ru.trim().to_string());
                    }
                    if let Some(pc) = body["polymer_class"].as_str().filter(|s| !s.trim().is_empty()) {
                        report.contract.molecule.polymer_class = Some(pc.trim().to_string());
                    }
                    if let Some(u2) = body["unit2_smiles"].as_str().filter(|s| !s.trim().is_empty()) {
                        report.contract.molecule.unit2_smiles = Some(u2.trim().to_string());
                    }
                    if let Some(mf) = body["unit1_mol_frac"].as_f64() {
                        report.contract.molecule.unit1_mol_frac = Some(mf.clamp(0.0, 1.0));
                    }
                    let Ok(mut st) = state.lock() else {
                        return err_response(500, "state lock poisoned");
                    };
                    if apply {
                        st.bus.replace_document(mol);
                    }
                    json_response(
                        200,
                        &json!({
                            "ok": true,
                            "applied": apply,
                            "report": report,
                            "document": st.doc_summary(),
                        }),
                    )
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/build_dimer_3d") => {
            let body = parse_json_body!(req);
            let d_pi = body["d_pi_ang"].as_f64().unwrap_or(3.45);
            let slip_x = body["slip_x_ang"].as_f64().unwrap_or(0.0);
            let slip_y = body["slip_y_ang"].as_f64().unwrap_or(0.0);
            let twist_deg = body["twist_deg"].as_f64().unwrap_or(0.0);
            if !d_pi.is_finite() || d_pi < 0.0 {
                return err_response(400, "d_pi_ang must be finite and non-negative");
            }

            let (donor, slot_b, py_exe) = match state.lock() {
                Ok(st) => (st.bus.mol.clone(), st.monomer_slots[1].clone(), st.python_exe.clone()),
                Err(_) => return err_response(500, "state lock poisoned"),
            };
            let acceptor = if let Some(smi) = body["acceptor_smiles"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                match python_worker::build_smiles_optional(py_exe.as_deref(), smi) {
                    Ok(mut m) => {
                        m.name = body["acceptor_name"]
                            .as_str()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or("Acceptor")
                            .to_string();
                        m
                    }
                    Err(e) => return err_response(400, format!("受体 SMILES 解析失败: {e}")),
                }
            } else if let Some(scaf_name) = body["acceptor_scaffold"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                let scaf = match molforge_core::indigo_mlip::get_scaffold(scaf_name) {
                    Ok(s) => s,
                    Err(e) => return err_response(400, e.to_string()),
                };
                match python_worker::build_smiles_optional(py_exe.as_deref(), &scaf.smiles) {
                    Ok(mut m) => {
                        m.name = scaf.name;
                        m
                    }
                    Err(e) => return err_response(400, e.to_string()),
                }
            } else if let Some(preset_name) = body["acceptor_preset"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                match presets::build_preset(preset_name).ok_or_else(|| format!("unknown preset '{preset_name}'")) {
                    Ok(m) => m,
                    Err(e) => return err_response(400, e.to_string()),
                }
            } else if let Some(b) = slot_b {
                b
            } else {
                donor.clone()
            };

            match molforge_core::opv_ecosystem::build_pi_pi_dimer_3d(&donor, &acceptor, d_pi, slip_x, slip_y, twist_deg) {
                Ok((dimer, report)) => {
                    let Ok(mut st) = state.lock() else {
                        return err_response(500, "state lock poisoned");
                    };
                    st.bus.replace_document(dimer);
                    json_response(
                        200,
                        &json!({
                            "ok": true,
                            "report": report,
                            "document": st.doc_summary(),
                        }),
                    )
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/build_blend_box_3d") => {
            let body = parse_json_body!(req);
            let count_a = body["count_a"].as_u64().unwrap_or(2) as usize;
            let count_b = body["count_b"].as_u64().unwrap_or(0) as usize;
            let density = body["target_density_g_cm3"].as_f64().unwrap_or(0.35);

            let (mol_a, slot_b, py_exe) = match state.lock() {
                Ok(st) => (st.bus.mol.clone(), st.monomer_slots[1].clone(), st.python_exe.clone()),
                Err(_) => return err_response(500, "state lock poisoned"),
            };
            let opt_b = if count_b == 0 {
                None
            } else if let Some(xyz_b) = body["partner_xyz"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                let pname = body["partner_name"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Partner_B");
                match molforge_core::io::parse_xyz(xyz_b, pname) {
                    Ok(m) => Some(m),
                    Err(e) => return err_response(400, format!("组分 B XYZ 解析失败: {e}")),
                }
            } else if let Some(smi) = body["partner_smiles"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                match python_worker::build_smiles_optional(py_exe.as_deref(), smi) {
                    Ok(mut m) => {
                        m.name = body["partner_name"]
                            .as_str()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or("Partner_B")
                            .to_string();
                        Some(m)
                    }
                    Err(e) => return err_response(400, format!("组分 B SMILES 解析失败: {e}")),
                }
            } else if let Some(preset_name) = body["partner_preset"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                match presets::build_preset(preset_name).ok_or_else(|| format!("unknown preset '{preset_name}'")) {
                    Ok(m) => Some(m),
                    Err(e) => return err_response(400, e.to_string()),
                }
            } else {
                slot_b
            };

            let mut comps: Vec<(&molforge_core::model::Molecule, &str, usize)> = vec![(&mol_a, "donor", count_a)];
            if let Some(ref mb) = opt_b {
                comps.push((mb, "acceptor", count_b));
            }
            match molforge_core::opv_ecosystem::build_periodic_blend_box_3d(&comps, density) {
                Ok((boxed, report)) => {
                    let Ok(mut st) = state.lock() else {
                        return err_response(500, "state lock poisoned");
                    };
                    st.bus.replace_document(boxed);
                    json_response(
                        200,
                        &json!({
                            "ok": true,
                            "report": report,
                            "document": st.doc_summary(),
                        }),
                    )
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/qc_couplings") => {
            let body = parse_json_body!(req);
            let Some(raw_dir) = body["out_dir"].as_str() else {
                return err_response(400, "out_dir required");
            };
            let safe_dir = match sanitize_disk_dir(raw_dir) {
                Ok(d) => d,
                Err(e) => return err_response(400, e),
            };
            let c_req = molforge_core::opv_forcefield::CalchemCliRequest {
                xc: body["xc"].as_str().unwrap_or("b3lyp").to_string(),
                basis: body["basis"].as_str().unwrap_or("sto-3g").to_string(),
                charge: body["charge"].as_i64().unwrap_or(0) as i32,
                multiplicity: body["multiplicity"].as_u64().unwrap_or(1).max(1) as usize,
                gpu: body["gpu"].as_bool().unwrap_or(false),
                write_fchk: body["write_fchk"].as_bool().unwrap_or(true),
                frag_split: body["frag_split"].as_u64().map(|v| v as usize),
            };
            let mol = match state.lock() {
                Ok(st) => st.bus.mol.clone(),
                Err(_) => return err_response(500, "state lock poisoned"),
            };
            match molforge_core::opv_forcefield::run_calchem_cli_couplings(&mol, &safe_dir, &c_req)
            {
                Ok(couplings) => json_response(200, &json!({ "ok": true, "couplings": couplings })),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/fit_dihedral_rb") => {
            let body = parse_json_body!(req);
            let Some(pts_arr) = body["points"].as_array() else {
                return err_response(400, "points array [[angle_deg, energy], ...] required");
            };
            let mut pts = Vec::with_capacity(pts_arr.len());
            for item in pts_arr {
                if let (Some(a), Some(e)) = (item[0].as_f64(), item[1].as_f64()) {
                    pts.push((a, e));
                }
            }
            let in_kcal = body["energies_in_kcal"].as_bool().unwrap_or(false);
            match molforge_core::opv_forcefield::fit_rb_dihedral_from_pes(&pts, in_kcal) {
                Ok((coeffs, rmse)) => json_response(
                    200,
                    &json!({
                        "ok": true,
                        "rb_coeffs_kj_mol": coeffs,
                        "rmse_kj_mol": rmse,
                    }),
                ),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/import_itp") => {
            let body = parse_json_body!(req);
            let Some(itp_text) = body["itp_text"].as_str() else {
                return err_response(400, "itp_text required");
            };
            match molforge_core::opv_forcefield::parse_external_itp(itp_text) {
                Ok(summary) => json_response(200, &json!({ "ok": true, "summary": summary })),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/export_md_bundle") => {
            let body = parse_json_body!(req);
            let Some(raw_dir) = body["out_dir"].as_str() else {
                return err_response(400, "out_dir required");
            };
            let safe_dir = match sanitize_disk_dir(raw_dir) {
                Ok(d) => d,
                Err(e) => return err_response(400, e),
            };
            let qc_couplings: Option<molforge_core::opv_forcefield::OpvQcCouplingsV1> =
                body.get("qc_couplings").and_then(|v| {
                    if v.is_null() {
                        None
                    } else {
                        serde_json::from_value(v.clone()).ok()
                    }
                });
            let bundle_req = molforge_core::opv_ecosystem::MdBundleExportRequest {
                engine: body["engine"].as_str().unwrap_or("dynamol").to_string(),
                temp_k: body["temp_k"].as_f64().unwrap_or(300.0),
                dt_ps: body["dt_ps"].as_f64().unwrap_or(0.002),
                nsteps: body["nsteps"].as_u64().unwrap_or(500_000),
                include_lammps: body["include_lammps"].as_bool().unwrap_or(true),
                source_smiles: body["source_smiles"].as_str().map(String::from),
                qc_couplings,
                external_itp_text: body["external_itp_text"].as_str().map(String::from),
                thin_film_3dc: body["thin_film_3dc"].as_bool().unwrap_or(false),
                hpc_scheduler: body["hpc_scheduler"].as_str().map(String::from),
                energygrps: body["energygrps"].as_array().map(|a| {
                    a.iter().filter_map(|v| v.as_str().map(String::from)).collect()
                }),
                freezegrps: body["freezegrps"].as_array().map(|a| {
                    a.iter().filter_map(|v| v.as_str().map(String::from)).collect()
                }),
                evap_z_nm: body["evap_z_nm"].as_f64(),
            };
            let mol = match state.lock() {
                Ok(st) => st.bus.mol.clone(),
                Err(_) => return err_response(500, "state lock poisoned"),
            };
            match molforge_core::opv_ecosystem::export_dynamol_run_bundle(&mol, &safe_dir, &bundle_req) {
                Ok(res) => json_response(200, &json!({ "ok": true, "result": res })),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/verify-bundle") => {
            let body = parse_json_body!(req);
            let Some(raw_dir) = body["bundle_dir"].as_str() else {
                return err_response(400, "bundle_dir required");
            };
            let safe_dir = match sanitize_disk_dir(raw_dir) {
                Ok(d) => d,
                Err(e) => return err_response(400, e),
            };
            let report = molforge_core::opv_ecosystem::verify_dynamol_run_bundle(&safe_dir);
            json_response(200, &json!({ "ok": true, "report": report }))
        }
        (Method::Post, "/api/opv/handoff") => {
            let body = parse_json_body!(req);
            let target = body["target"].as_str().unwrap_or("molnova");
            let launch = body["launch"].as_bool().unwrap_or(false);
            let Some(raw_dir) = body["out_dir"].as_str() else {
                return err_response(400, "out_dir required");
            };
            let safe_dir = match sanitize_disk_dir(raw_dir) {
                Ok(d) => d,
                Err(e) => return err_response(400, e),
            };
            let wfn_path = if let Some(wp) = body["wavefunction_path"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                match sanitize_disk_path(wp, &["fch", "fchk", "wfn", "wfx", "molden", "cube", "cub", "xyz"]) {
                    Ok(p) => Some(p),
                    Err(e) => return err_response(400, e),
                }
            } else {
                None
            };
            let (mol, paths) = match state.lock() {
                Ok(st) => (st.bus.mol.clone(), st.engine_paths.clone()),
                Err(_) => return err_response(500, "state lock poisoned"),
            };
            match molforge_core::opv_ecosystem::handoff_to_ecosystem_tool(
                &mol,
                target,
                &safe_dir,
                wfn_path.as_deref(),
                launch,
                &paths,
            ) {
                Ok(res) => json_response(200, &json!({ "ok": true, "result": res })),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Get, "/api/opv/solvents") => {
            let items = molforge_core::opv_batch::list_opv_solvents();
            json_response(200, &json!({ "ok": true, "items": items }))
        }
        (Method::Post, "/api/opv/batch_ingest") => {
            let body = parse_json_body!(req);
            let Some(payload) = body["jsonl"].as_str().or_else(|| body["payload"].as_str()) else {
                return err_response(400, "jsonl or payload string required");
            };
            let ssot_dir = if let Some(d) = body["ssot_out_dir"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                match sanitize_disk_dir(d) {
                    Ok(p) => Some(p),
                    Err(e) => return err_response(400, e),
                }
            } else {
                None
            };
            match molforge_core::opv_batch::ingest_opv_batch_jsonl(payload, ssot_dir.as_deref()) {
                Ok(report) => json_response(200, &json!({ "ok": true, "report": report })),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/build_evap_slab_3d") => {
            let body = parse_json_body!(req);
            let donor_count = body["donor_count"].as_u64().unwrap_or(2) as usize;
            let acceptor_count = body["acceptor_count"].as_u64().unwrap_or(0) as usize;
            let guest_count = body["guest_count"].as_u64().unwrap_or(0) as usize;
            let solvent_id = body["solvent_id"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let solvent_count = body["solvent_count"].as_u64().unwrap_or(0) as usize;
            let additive_id = body["additive_id"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let additive_count = body["additive_count"].as_u64().unwrap_or(0) as usize;
            let density = body["target_density_g_cm3"].as_f64().unwrap_or(0.55);
            let vacuum_gap = body["vacuum_gap_ang"].as_f64().unwrap_or(30.0);

            let acceptor_mol = if acceptor_count > 0 {
                if let Some(xyz) = body["acceptor_xyz"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    match io::parse_xyz(xyz, body["acceptor_name"].as_str().unwrap_or("Acceptor")) {
                        Ok(m) => Some(m),
                        Err(e) => return err_response(400, format!("acceptor_xyz parse failed: {e}")),
                    }
                } else if let Some(pid) = body["acceptor_preset"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    presets::build_preset(pid)
                } else {
                    None
                }
            } else {
                None
            };
            let guest_mol = if guest_count > 0 {
                if let Some(xyz) = body["guest_xyz"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    match io::parse_xyz(xyz, body["guest_name"].as_str().unwrap_or("Guest")) {
                        Ok(m) => Some(m),
                        Err(e) => return err_response(400, format!("guest_xyz parse failed: {e}")),
                    }
                } else {
                    None
                }
            } else {
                None
            };

            let donor = match state.lock() {
                Ok(st) => st.bus.mol.clone(),
                Err(_) => return err_response(500, "state lock poisoned"),
            };
            match molforge_core::opv_batch::build_multicomponent_slab_3d(
                &donor,
                donor_count,
                acceptor_mol.as_ref(),
                acceptor_count,
                guest_mol.as_ref(),
                guest_count,
                solvent_id,
                solvent_count,
                additive_id,
                additive_count,
                density,
                vacuum_gap,
            ) {
                Ok((boxed, report)) => {
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.bus.replace_document(boxed);
                    json_response(
                        200,
                        &json!({
                            "ok": true,
                            "report": report,
                            "document": st.doc_summary(),
                        }),
                    )
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Get, "/api/opv/lake/status") => {
            let st = molforge_core::opv_lake::get_lake_status();
            json_response(200, &json!({ "ok": true, "status": st }))
        }
        (Method::Post, "/api/opv/lake/search") => {
            let body = parse_json_body!(req);
            let query = body["query"].as_str().unwrap_or("");
            let role = body["role"].as_str().unwrap_or("all");
            let limit = body["limit"].as_u64().unwrap_or(40) as usize;
            let res = molforge_core::opv_lake::search_lake_molecules(query, role, limit);
            json_response(200, &json!({ "ok": true, "result": res }))
        }
        (Method::Post, "/api/opv/lake/load") => {
            let body = parse_json_body!(req);
            let Some(identifier) = body["identifier"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                return err_response(400, "identifier required");
            };
            let apply = body["apply"].as_bool().unwrap_or(true);
            let py_exe = match state.lock() {
                Ok(st) => st.python_exe.clone(),
                Err(_) => return err_response(500, "state lock poisoned"),
            };
            match molforge_core::opv_lake::load_lake_molecule(identifier, py_exe.as_deref()) {
                Ok((mol, report, contract)) => {
                    let Ok(mut st) = state.lock() else {
                        return err_response(500, "state lock poisoned");
                    };
                    if apply {
                        st.bus.replace_document(mol);
                    }
                    json_response(
                        200,
                        &json!({
                            "ok": true,
                            "applied": apply,
                            "contract": contract,
                            "report": report,
                            "document": st.doc_summary(),
                        }),
                    )
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/lake/screen") => {
            let body = parse_json_body!(req);
            let screen_req: molforge_core::opv_lake::LakeScreenRequest =
                match serde_json::from_value(body) {
                    Ok(r) => r,
                    Err(e) => return err_response(400, format!("invalid screening request: {e}")),
                };
            let py_exe = match state.lock() {
                Ok(st) => st.python_exe.clone(),
                Err(_) => return err_response(500, "state lock poisoned"),
            };
            match molforge_core::opv_lake::run_lake_screening(&screen_req, py_exe.as_deref()) {
                Ok(screening) => json_response(200, &json!({ "ok": true, "screening": screening })),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/opv/refine_itp") => {
            let body = parse_json_body!(req);
            let Some(itp_text) = body["itp_text"].as_str() else {
                return err_response(400, "itp_text required");
            };
            let couplings: molforge_core::opv_forcefield::OpvQcCouplingsV1 =
                match serde_json::from_value(body["qc_couplings"].clone()) {
                    Ok(c) => c,
                    Err(e) => return err_response(400, format!("invalid qc_couplings: {e}")),
                };
            let target_q = body["target_net_charge"].as_i64().unwrap_or(0) as i32;
            match molforge_core::opv_batch::apply_qc_refinement_to_itp(itp_text, &couplings, target_q) {
                Ok(res) => json_response(200, &json!({ "ok": true, "result": res })),
                Err(e) => err_response(400, e.to_string()),
            }
        }
        _ => err_response(404, format!("unknown endpoint: {path}")),
    }
}
