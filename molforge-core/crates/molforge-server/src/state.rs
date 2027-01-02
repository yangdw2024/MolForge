//! Shared server state, JSON/binary response helpers, and analysis dispatch utilities.

use crate::security::sanitize_disk_path;
use molforge_core::commands::CommandBus;
use molforge_core::engines::{self, EnginePaths};
use molforge_core::hub::HubRegistry;
use molforge_core::jobs::JobQueue;
use molforge_core::presets;
use molforge_core::python_worker;
use molforge_core::qc;
use molforge_core::summary;
use molforge_core::workflow::WorkflowRun;
use molforge_core::{io, topology};
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use tiny_http::{Header, Request, Response, StatusCode};

pub type HttpResponse = Response<std::io::Cursor<Vec<u8>>>;

pub struct AppState {
    pub bus: CommandBus,
    pub monomer_slots: [Option<molforge_core::model::Molecule>; 2],
    pub engine_paths: EnginePaths,
    pub python_exe: Option<PathBuf>,
    pub jobs: JobQueue,
    pub hub: HubRegistry,
    pub workflow_runs: Vec<WorkflowRun>,
    pub preferences: Value,
    pub auth_token: String,
    pub bound_port: u16,
}

impl AppState {
    pub fn new(auth_token: String, bound_port: u16) -> Self {
        let initial = presets::build_preset("caffeine")
            .unwrap_or_else(|| molforge_core::model::Molecule::new("Untitled"));
        let python_exe = python_worker::discover_python();
        Self {
            bus: CommandBus::new(initial),
            monomer_slots: [None, None],
            engine_paths: EnginePaths::default(),
            python_exe,
            jobs: JobQueue::new(),
            hub: HubRegistry::new(),
            workflow_runs: Vec::new(),
            preferences: json!({
                "theme": "obsidian",
                "render_mode": "ball_and_stick",
                "show_hydrogens": true,
                "ai_provider": "openai-compatible",
                "ai_model": "",
                "ai_base_url": ""
            }),
            auth_token,
            bound_port,
        }
    }

    pub fn monomer_slots_json(&self) -> Value {
        let fmt_slot = |opt: &Option<molforge_core::model::Molecule>| -> Value {
            match opt {
                Some(m) => json!({
                    "name": m.name,
                    "formula": summary::formula(m),
                    "molecular_weight": summary::molecular_weight(m),
                    "num_atoms": m.atoms.len(),
                    "num_bonds": m.bonds.len(),
                }),
                None => Value::Null,
            }
        };
        json!({
            "ok": true,
            "slot_a": fmt_slot(&self.monomer_slots[0]),
            "slot_b": fmt_slot(&self.monomer_slots[1]),
        })
    }

    pub fn doc_summary(&self) -> summary::DocumentSummary {
        summary::summarize(&self.bus, presets::preset_names())
    }
}

pub fn json_response(status: u16, body: &Value) -> Response<std::io::Cursor<Vec<u8>>> {
    let bytes = serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec());
    let mut resp = Response::from_data(bytes).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes("Content-Type", "application/json; charset=utf-8") {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
        resp.add_header(h);
    }
    resp
}

pub fn bin_response(status: u16, bytes: Vec<u8>) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut resp = Response::from_data(bytes).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes("Content-Type", "application/octet-stream") {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
        resp.add_header(h);
    }
    resp
}

pub fn err_response(status: u16, msg: impl Into<String>) -> Response<std::io::Cursor<Vec<u8>>> {
    json_response(status, &json!({ "ok": false, "error": msg.into() }))
}

pub const MAX_HTTP_JSON_BYTES: usize = 16 * 1024 * 1024;

pub fn read_bytes(req: &mut Request) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    req.as_reader()
        .take((MAX_HTTP_JSON_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|_| "failed to read request body".to_string())?;
    if buf.len() > MAX_HTTP_JSON_BYTES {
        return Err(format!("request body exceeds the {MAX_HTTP_JSON_BYTES}-byte limit"));
    }
    Ok(buf)
}

pub fn read_json(req: &mut Request) -> Result<Value, String> {
    let bytes = read_bytes(req)?;
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(json!({}));
    }
    serde_json::from_slice(&bytes).map_err(|_| "invalid json".to_string())
}

macro_rules! parse_json_body {
    ($req:expr) => {
        match $crate::state::read_json($req) {
            Ok(v) => v,
            Err(e) => return $crate::state::err_response(400, e),
        }
    };
}

pub fn hex_color(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

pub fn contrast_text(rgb: [u8; 3]) -> &'static str {
    let luma = 0.299 * rgb[0] as f64 + 0.587 * rgb[1] as f64 + 0.114 * rgb[2] as f64;
    if luma > 150.0 {
        "#0f172a"
    } else {
        "#f8fafc"
    }
}

pub fn format_calchem_json(res: &qc::CalchemScfResult, optimize: bool) -> Value {
    let ok = res.available
        && res.total_energy_hartree.is_finite()
        && res.total_energy_hartree != 0.0;
    const HARTREE_TO_EV: f64 = 27.211386245988;
    json!({
        "ok": ok,
        "mode": if optimize { "opt" } else { "sp" },
        "method": res.method,
        "basis": res.basis,
        "converged": res.converged,
        "iterations": res.iterations,
        "steps": res.iterations,
        "total_energy_hartree": if ok { json!(res.total_energy_hartree) } else { Value::Null },
        "homo_ev": res.homo_hartree.map(|v| v * HARTREE_TO_EV),
        "lumo_ev": res.lumo_hartree.map(|v| v * HARTREE_TO_EV),
        "gap_ev": res.gap_ev,
        "dipole_magnitude_debye": res.dipole_magnitude_debye,
        "n_ao": res.n_ao,
        "message": res.message,
        "error": if ok { Value::Null } else { json!(res.message) },
    })
}

pub fn dispatch_analysis(
    mol: &molforge_core::model::Molecule,
    analysis_id: &str,
    input_file: Option<&str>,
    paths: &EnginePaths,
) -> std::result::Result<(bool, Value), String> {
    let aid = analysis_id.trim().to_ascii_uppercase();
    if aid.starts_with("WFN") {
        let res = engines::run_multiwfn_native(mol, analysis_id, input_file, paths)
            .map_err(|e| e.to_string())?;
        let ok = res.ok;
        return Ok((ok, json!({ "ok": ok, "result": res })));
    }
    if aid.starts_with("CORE") || aid.contains("FRONTIER") || aid.contains("HOMO") {
        let tb = qc::run_tight_binding(mol).map_err(|e| e.to_string())?;
        return Ok((
            true,
            json!({
                "ok": true,
                "result": {
                    "analysis_id": analysis_id,
                    "title": format!("MolForge Native Tight-Binding ({analysis_id})"),
                    "status": "completed",
                    "summary": format!(
                        "HOMO = {:.3} eV, LUMO = {:.3} eV, Gap = {:.3} eV",
                        tb.homo_ev.unwrap_or(0.0),
                        tb.lumo_ev.unwrap_or(0.0),
                        tb.gap_ev.unwrap_or(0.0)
                    ),
                    "metrics": {
                        "pi_atoms": tb.num_pi_atoms,
                        "pi_electrons": tb.num_pi_electrons,
                        "homo_ev": tb.homo_ev,
                        "lumo_ev": tb.lumo_ev,
                        "gap_ev": tb.gap_ev,
                    },
                    "plot_x": (1..=tb.mo_energies_ev.len()).collect::<Vec<_>>(),
                    "plot_y": tb.mo_energies_ev,
                    "x_label": "Orbital Index",
                    "y_label": "Energy (eV)",
                }
            }),
        ));
    }
    if aid == "PROP-MPP" || aid.contains("MPP") || aid.contains("PLANAR") {
        let p = summary::compute_planarity(mol).map_err(|e| e.to_string())?;
        return Ok((
            true,
            json!({
                "ok": true,
                "result": {
                    "analysis_id": analysis_id,
                    "title": format!("分子平面性 SVD/Jacobi 实算 ({analysis_id})"),
                    "status": "completed",
                    "summary": format!(
                        "MPP = {:.4} Å, SDP = {:.4} Å, 最大离面 {:.4} Å ({} 重原子)",
                        p.mpp_angstrom, p.sdp_angstrom, p.max_deviation_angstrom, p.heavy_atom_count
                    ),
                    "metrics": {
                        "heavy_atom_count": p.heavy_atom_count,
                        "mpp_angstrom": (p.mpp_angstrom * 100000.0).round() / 100000.0,
                        "sdp_angstrom": (p.sdp_angstrom * 100000.0).round() / 100000.0,
                        "max_deviation_angstrom": (p.max_deviation_angstrom * 100000.0).round() / 100000.0,
                        "plane_normal": p.normal,
                    },
                    "plot_x": p.atom_indices,
                    "plot_y": p.signed_deviations_angstrom,
                    "x_label": "Heavy Atom Index",
                    "y_label": "Plane Deviation d_s (Å)",
                }
            }),
        ));
    }
    if aid == "PROP-TORSION" || aid.contains("TORSION") || aid.contains("DIHEDRAL") {
        let t = topology::compute_torsions(mol).map_err(|e| e.to_string())?;
        let cw_count = t
            .torsions
            .iter()
            .filter(|x| x.bond_type == "core-wing")
            .count();
        let plot_x: Vec<usize> = (1..=t.torsions.len()).collect();
        let plot_y: Vec<f64> = t.torsions.iter().map(|x| x.angle).collect();
        let first_desc = t
            .torsions
            .first()
            .map(|x| {
                format!(
                    "θ1 = {:.2}° (环间 {:.2}°, d = {:.3} Å, {})",
                    x.angle,
                    x.interplanar_deg.unwrap_or(0.0),
                    x.bond_length_a,
                    x.bond_type
                )
            })
            .unwrap_or_else(|| "未检测到环-环可旋转单键".to_string());
        return Ok((
            true,
            json!({
                "ok": true,
                "result": {
                    "analysis_id": analysis_id,
                    "title": format!("拓扑核-翼锐角二面角与构象锁 ({analysis_id})"),
                    "status": "completed",
                    "summary": format!(
                        "{}；共 {} 条旋转键（core-wing {}），{} 处弱相互作用锁（主核 {} 原子）",
                        first_desc,
                        t.torsions.len(),
                        cw_count,
                        t.short_contacts.len(),
                        t.core_atoms.len()
                    ),
                    "metrics": {
                        "torsion_count": t.torsions.len(),
                        "core_wing_count": cw_count,
                        "short_contact_count": t.short_contacts.len(),
                        "core_atoms": t.core_atoms,
                        "axis_used": t.axis_used,
                        "torsions": t.torsions,
                        "short_contacts": t.short_contacts,
                    },
                    "plot_x": plot_x,
                    "plot_y": plot_y,
                    "x_label": "Torsion Bond Index",
                    "y_label": "Acute Torsion Angle (°)",
                }
            }),
        ));
    }
    if aid == "MD-RDF" || aid == "MD-01" || aid.contains("RDF") {
        let r = engines::compute_pairwise_rdf(mol, 12.0, 80).map_err(|e| e.to_string())?;
        return Ok((
            true,
            json!({
                "ok": true,
                "result": {
                    "analysis_id": analysis_id,
                    "title": format!("径向分布函数 RDF g(r) 实算 ({analysis_id})"),
                    "status": "completed",
                    "summary": format!(
                        "首峰 r = {:.2} Å (g(r) = {:.2}), {} 原子 / {} 原子对",
                        r.first_peak_r_angstrom, r.first_peak_g_r, r.num_atoms, r.num_pairs
                    ),
                    "metrics": {
                        "mode": r.mode,
                        "num_atoms": r.num_atoms,
                        "num_pairs": r.num_pairs,
                        "volume_a3": r.volume_a3,
                        "first_peak_r_angstrom": r.first_peak_r_angstrom,
                        "first_peak_g_r": r.first_peak_g_r,
                    },
                    "plot_x": r.r_angstrom,
                    "plot_y": r.g_r,
                    "x_label": "Distance r (Å)",
                    "y_label": "g(r)",
                }
            }),
        ));
    }
    if aid == "QC-01" {
        let (chg, mult, _) = summary::resolve_spin_state(mol);
        let res = qc::run_calchem(mol, "HF", "STO-3G", chg, mult as usize, false)
            .map_err(|e| e.to_string())?;
        let ok = res.available && res.total_energy_hartree.is_finite() && res.total_energy_hartree != 0.0;
        return Ok((
            ok,
            json!({
                "ok": ok,
                "result": {
                    "analysis_id": analysis_id,
                    "title": "CalChem v0.3.0 HF/STO-3G 实算",
                    "status": if ok { "completed" } else { "unavailable" },
                    "summary": res.message,
                    "metrics": {
                        "total_energy_hartree": res.total_energy_hartree,
                        "dipole_magnitude_debye": res.dipole_magnitude_debye,
                        "n_ao": res.n_ao,
                        "iterations": res.iterations,
                    },
                    "plot_x": [],
                    "plot_y": [],
                    "x_label": "",
                    "y_label": "",
                }
            }),
        ));
    }
    Ok((
        false,
        json!({
            "ok": false,
            "result": {
                "analysis_id": analysis_id,
                "title": format!("未接入真实引擎 ({analysis_id})"),
                "status": "unavailable",
                "summary": "该分析项目尚未接入真实计算引擎，系统拒绝返回模拟数据。可选：CORE-01 / PROP-MPP / MD-RDF / QC-01 / WFN-01,06,08,12。",
                "metrics": {},
                "plot_x": [],
                "plot_y": [],
                "x_label": "",
                "y_label": "",
            }
        }),
    ))
}

pub fn read_energy_from_qc_file(path: &str) -> std::result::Result<f64, String> {
    let safe_path = sanitize_disk_path(
        path,
        &["log", "out", "fchk", "fch", "wfn", "wfx", "molden", "txt", "dat"],
    )?;
    let bytes = std::fs::read(&safe_path).map_err(|e| format!("读取 '{}' 失败: {e}", safe_path.display()))?;
    let text = io::decode_text_bytes(&bytes);
    let parsed = qc::parse_qc_log(&text).map_err(|e| e.to_string())?;
    parsed
        .total_energy_hartree
        .ok_or_else(|| format!("'{}' 中未解析到 SCF 总能量 (Hartree)", safe_path.display()))
}

pub fn parse_vec3(v: &Value) -> Option<[f64; 3]> {
    let arr = v.as_array()?;
    if arr.len() < 3 {
        return None;
    }
    Some([arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?])
}
