//! HTTP routes group: `analysis`.

#![allow(unused_imports, unused_variables)]

use crate::security::{
    mask_preferences, sanitize_disk_path, sanitize_engine_override, validate_ai_base_url,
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
                let st = state.lock().unwrap();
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
            let st = state.lock().unwrap();
            let (charge, mult, _) = summary::resolve_spin_state(&st.bus.mol);
            let content = match engine.to_ascii_lowercase().as_str() {
                "orca" => io::write_orca_inp(&st.bus.mol, method, basis, charge, mult, true),
                "rest" => io::write_rest_ctrl(&st.bus.mol, method, basis, charge, mult),
                "xtb" => io::write_xtb_input(&st.bus.mol, method, charge, mult),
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
                let st = state.lock().unwrap();
                let (c, m, _) = summary::resolve_spin_state(&st.bus.mol);
                (st.bus.mol.clone(), c, m as usize)
            };
            match qc::run_calchem(&mol, &method, &basis, charge, mult, optimize) {
                Ok(res) => {
                    if let Some(new_pos) = &res.optimized_positions {
                        let mut st = state.lock().unwrap();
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
                let st = state.lock().unwrap();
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
                            let mut st = state.lock().unwrap();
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
                let st = state.lock().unwrap();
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
                let st = state.lock().unwrap();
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
                let st = state.lock().unwrap();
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
                let st = state.lock().unwrap();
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
                let st = state.lock().unwrap();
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
                        let mut st = state.lock().unwrap();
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
            let mut mol = state.lock().unwrap().bus.mol.clone();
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
            let paths = state.lock().unwrap().engine_paths.clone();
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
                let st = state.lock().unwrap();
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
                        let mut st = state.lock().unwrap();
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
        _ => err_response(404, format!("unknown endpoint: {path}")),
    }
}
