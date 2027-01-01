//! HTTP routes group: `document`.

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

fn validate_inline_document_path(raw: &str, allowed_exts: &[&str]) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("path is required for inline content".to_string());
    }
    let path = std::path::Path::new(trimmed);
    if path.is_absolute()
        || trimmed.replace('\\', "/").split('/').any(|part| part == "..")
    {
        return Err("inline content path must be a relative, non-traversing filename".to_string());
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !allowed_exts.iter().any(|allowed| *allowed == ext) {
        return Err(format!("unsupported file extension '.{ext}'"));
    }
    Ok(())
}


pub fn handle(
    method: Method,
    path: &str,
    req: &mut Request,
    state: &Arc<Mutex<AppState>>,
) -> HttpResponse {
    match (method, path) {
        (Method::Get, "/api/health") => {
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            json_response(
                200,
                &json!({
                    "ok": true,
                    "version": env!("CARGO_PKG_VERSION"),
                    "core": "molforge-rust",
                    "calchem": cfg!(feature = "calchem"),
                    "python_worker": st.python_exe.is_some(),
                    "document": st.doc_summary(),
                }),
            )
        }
        (Method::Get, "/api/document") => {
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            json_response(200, &json!(st.doc_summary()))
        }
        (Method::Get, "/api/document/binary") => {
            let bytes = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                binary::encode_molf_v1(&st.bus.mol)
            };
            bin_response(200, bytes)
        }
        (Method::Get, "/api/atoms") => {
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            let mol = &st.bus.mol;
            let limit = 5000usize;
            let truncated = mol.atoms.len() > limit;
            let atoms: Vec<Value> = mol
                .atoms
                .iter()
                .take(limit)
                .enumerate()
                .map(|(i, a)| {
                    let rgb = a.color.unwrap_or_else(|| elements::rgb(a.z));
                    json!({
                        "index": i,
                        "atom_id": a.id,
                        "display_id": i + 1,
                        "symbol": elements::symbol_of(a.z),
                        "atomic_num": a.z,
                        "x2": a.pos2[0],
                        "y2": a.pos2[1],
                        "x": a.pos[0],
                        "y": a.pos[1],
                        "z": a.pos[2],
                        "formal_charge": a.charge,
                        "color": rgb,
                        "attachment_point": a.attachment_point,
                        "label_override": a.label_override,
                        "lock_2d": a.lock_2d,
                    })
                })
                .collect();
            let bonds: Vec<Value> = mol
                .bonds
                .iter()
                .filter_map(|b| {
                    let i = mol.atom_index(b.a)?;
                    let j = mol.atom_index(b.b)?;
                    if i < limit && j < limit {
                        Some(json!({
                            "bond_id": b.id,
                            "i": i,
                            "j": j,
                            "order": b.order,
                            "aromatic": b.aromatic,
                            "stereo": b.stereo.as_str(),
                        }))
                    } else {
                        None
                    }
                })
                .collect();
            json_response(
                200,
                &json!({
                    "truncated": truncated,
                    "num_atoms": mol.atoms.len(),
                    "atoms": atoms,
                    "bonds": bonds,
                    "annotations": mol.annotations,
                    "style_2d": mol.style_2d.as_str(),
                    "style_metrics": mol.style_2d.metrics(),
                }),
            )
        }
        (Method::Get, "/api/elements") => {
            let items: Vec<Value> = elements::all()
                .iter()
                .map(|e| {
                    let rgb = elements::rgb(e.z);
                    json!({
                        "atomic_number": e.z,
                        "symbol": e.symbol,
                        "name": e.name,
                        "name_cn": e.name_cn,
                        "atomic_weight": e.weight,
                        "electronegativity": e.en,
                        "vdw_radius": e.vdw,
                        "covalent_radius": e.cov,
                        "electron_config": e.config,
                        "group": e.group,
                        "period": e.period,
                        "block": e.block,
                        "category": e.category,
                        "hex_color": hex_color(rgb),
                        "text_color": contrast_text(rgb),
                    })
                })
                .collect();
            json_response(200, &json!({ "elements": items }))
        }
        (Method::Get, "/api/fragments") => {
            let items: Vec<Value> = presets::fragment_catalog()
                .into_iter()
                .map(|f| {
                    json!({
                        "id": f.id,
                        "name_cn": f.label,
                        "name_en": f.label,
                        "formula": f.formula,
                        "category": f.category,
                        "smiles": "",
                        "attachment_bond_order": 1,
                        "num_atoms": f.atoms.len(),
                        "description": f.label,
                    })
                })
                .collect();
            json_response(200, &json!({ "fragments": items }))
        }
        (Method::Get, "/api/library/presets") => {
            let items: Vec<Value> = presets::preset_catalog()
                .into_iter()
                .filter_map(|p| {
                    let mol = presets::build_preset(p.id)?;
                    let (_, mult, _) = summary::resolve_spin_state(&mol);
                    let atoms_2d: Vec<Value> = mol
                        .atoms
                        .iter()
                        .enumerate()
                        .map(|(i, a)| {
                            json!({
                                "index": i,
                                "symbol": elements::symbol_of(a.z),
                                "atomic_num": a.z,
                                "x2": a.pos2[0],
                                "y2": a.pos2[1],
                                "color": elements::rgb(a.z),
                            })
                        })
                        .collect();
                    let bonds_2d: Vec<Value> = mol
                        .bonds
                        .iter()
                        .filter_map(|b| {
                            Some(json!({
                                "i": mol.atom_index(b.a)?,
                                "j": mol.atom_index(b.b)?,
                                "order": b.order,
                                "aromatic": b.aromatic,
                            }))
                        })
                        .collect();
                    Some(json!({
                        "id": p.id,
                        "name": p.name,
                        "label": p.name,
                        "category": p.category,
                        "smiles": p.smiles,
                        "formula": summary::formula(&mol),
                        "molecular_weight": summary::molecular_weight(&mol),
                        "num_atoms": mol.atoms.len(),
                        "num_bonds": mol.bonds.len(),
                        "multiplicity": mult,
                        "preview_2d": { "atoms": atoms_2d, "bonds": bonds_2d },
                    }))
                })
                .collect();
            json_response(200, &json!({ "items": items }))
        }
        (Method::Post, "/api/library/inspect_smiles") => {
            let body = parse_json_body!(req);
            let items: Vec<Value> = body["items"].as_array().cloned().unwrap_or_default();
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            let inspected = python_worker::inspect_smiles_batch_via_worker(st.python_exe.as_deref(), &items);
            json_response(200, &json!({ "ok": true, "items": inspected }))
        }
        (Method::Post, "/api/build/preset") => {
            let body = parse_json_body!(req);
            let Some(name) = body["id"]
                .as_str()
                .or_else(|| body["name"].as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return err_response(400, "preset id or name is required");
            };
            let Some(mol) = presets::build_preset(name) else {
                return err_response(404, format!("unknown preset '{name}'"));
            };
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            st.bus.replace_document(mol);
            json_response(200, &json!({ "ok": true, "document": st.doc_summary() }))
        }
        (Method::Post, "/api/build/smiles") => {
            let body = parse_json_body!(req);
            let smiles = body["smiles"].as_str().unwrap_or("").trim();
            if smiles.is_empty() {
                return err_response(400, "smiles is required");
            }
            let py = {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                st.python_exe.clone()
            };
            match python_worker::build_smiles_optional(py.as_deref(), smiles) {
                Ok(mol) => {
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.bus.replace_document(mol);
                    json_response(200, &json!({ "ok": true, "document": st.doc_summary() }))
                }
                Err(e) => err_response(503, e.to_string()),
            }
        }
        (Method::Post, "/api/open") => {
            let body = parse_json_body!(req);
            let file_path = body["path"].as_str().unwrap_or("");
            if body["content_base64"].is_string() || body["content"].is_string() {
                if let Err(e) = validate_inline_document_path(
                    file_path,
                    &[
                        "xyz", "pdb", "ent", "mol", "sdf", "cif", "mol2", "gjf", "com",
                        "in", "inp", "mforge", "json", "smi", "log", "fchk", "fch",
                        "wfn", "wfx", "molden", "cub", "cube", "poscar", "contcar", "vasp",
                        "cdxml",
                    ],
                ) {
                    return err_response(400, e);
                }
            }
            let content_bytes = if let Some(b64) = body["content_base64"].as_str() {
                match base64::engine::general_purpose::STANDARD.decode(b64) {
                    Ok(b) => b,
                    Err(e) => return err_response(400, format!("invalid base64: {e}")),
                }
            } else if let Some(txt) = body["content"].as_str() {
                txt.as_bytes().to_vec()
            } else if !file_path.is_empty() {
                let safe_path = match sanitize_disk_path(
                    file_path,
                    &[
                        "xyz", "pdb", "ent", "mol", "sdf", "cif", "mol2", "gjf", "com",
                        "in", "inp", "mforge", "json", "smi", "log", "fchk", "fch",
                        "wfn", "wfx", "molden", "cub", "cube", "poscar", "contcar", "vasp",
                        "cdxml",
                    ],
                ) {
                    Ok(sp) => sp,
                    Err(e) => return err_response(400, e),
                };
                match std::fs::read(&safe_path) {
                    Ok(b) => b,
                    Err(e) => return err_response(400, format!("failed to read '{}': {e}", safe_path.display())),
                }
            } else {
                return err_response(400, "path or content is required");
            };

            let t0 = std::time::Instant::now();
            match io::open_by_extension(file_path, &content_bytes) {
                Ok(mol) => {
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.bus.replace_document(mol);
                    json_response(
                        200,
                        &json!({
                            "ok": true,
                            "parse_ms": t0.elapsed().as_secs_f64() * 1000.0,
                            "document": st.doc_summary(),
                        }),
                    )
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/export") => {
            let body = parse_json_body!(req);
            let fmt = body["format"].as_str().unwrap_or("xyz").to_ascii_lowercase();
            let out_path = body["path"].as_str();
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            let (charge, mult, _) = summary::resolve_spin_state(&st.bus.mol);
            let content = match fmt.as_str() {
                "xyz" => io::write_xyz(&st.bus.mol),
                "pdb" => io::write_pdb(&st.bus.mol),
                "mol" | "sdf" => io::write_mol_v2000(&st.bus.mol),
                "cdxml" => {
                    let style = body["style"]
                        .as_str()
                        .map(molforge_core::model::StylePreset2D::from_str_loose)
                        .unwrap_or(st.bus.mol.style_2d);
                    let multipage = body["multipage"].as_bool().unwrap_or(true);
                    let opts = molforge_core::cdxml::CdxmlExportOptions {
                        style,
                        multipage,
                        include_annotations: true,
                    };
                    molforge_core::cdxml::write_cdxml(&st.bus.mol, &opts)
                }
                "gjf" => io::write_gjf(&st.bus.mol, "B3LYP", "6-31G(d)", charge, mult, true),
                "inp" | "orca" => io::write_orca_inp(&st.bus.mol, "B3LYP", "def2-SVP", charge, mult, true),
                "rest" | "ctrl" => io::write_rest_ctrl(&st.bus.mol, "b3lyp", "def2-SVP", charge, mult),
                _ => return err_response(400, format!("unsupported export format '{fmt}'")),
            };
            if let Some(p) = out_path {
                let safe_path = match sanitize_disk_path(
                    p,
                    &["xyz", "pdb", "mol", "sdf", "cdxml", "gjf", "inp", "orca", "rest", "ctrl"],
                ) {
                    Ok(sp) => sp,
                    Err(e) => return err_response(400, e),
                };
                if let Err(e) = std::fs::write(&safe_path, content.as_bytes()) {
                    return err_response(500, format!("failed to write '{}': {e}", safe_path.display()));
                }
            }
            let filename = format!("{}.{fmt}", st.bus.mol.name.replace(' ', "_"));
            json_response(
                200,
                &json!({ "ok": true, "format": fmt, "filename": filename, "content": content }),
            )
        }
        (Method::Post, "/api/project/export_mforge_bytes") => {
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            match io::export_mforge_bytes(&st.bus.mol) {
                Ok(bytes) => {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                    json_response(200, &json!({ "ok": true, "base64": b64, "document": st.doc_summary() }))
                }
                Err(e) => err_response(500, e.to_string()),
            }
        }
        (Method::Post, "/api/project/import_mforge_bytes") => {
            let body = parse_json_body!(req);
            let raw = if let Some(b64) = body["base64"].as_str() {
                match base64::engine::general_purpose::STANDARD.decode(b64) {
                    Ok(b) => b,
                    Err(e) => return err_response(400, format!("invalid base64: {e}")),
                }
            } else {
                return err_response(400, "base64 is required");
            };
            match io::import_mforge_bytes(&raw) {
                Ok(mut mol) => {
                    if let Some(sp) = body["source_path"].as_str() {
                        mol.source_path = Some(sp.to_string());
                    }
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.bus.replace_document(mol);
                    json_response(200, &json!({ "ok": true, "document": st.doc_summary() }))
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        (Method::Post, "/api/project/save_mforge") => {
            let body = parse_json_body!(req);
            let Some(p) = body["path"].as_str() else {
                return err_response(400, "path is required");
            };
            let safe_path = match sanitize_disk_path(p, &["mforge"]) {
                Ok(sp) => sp,
                Err(e) => return err_response(400, e),
            };
            let st = state.lock().unwrap_or_else(|e| e.into_inner());
            match io::export_mforge_bytes(&st.bus.mol) {
                Ok(bytes) => match std::fs::write(&safe_path, bytes) {
                    Ok(_) => json_response(200, &json!({ "ok": true, "path": safe_path.to_string_lossy() })),
                    Err(e) => err_response(500, e.to_string()),
                },
                Err(e) => err_response(500, e.to_string()),
            }
        }
        (Method::Post, "/api/project/open_mforge") => {
            let body = parse_json_body!(req);
            let Some(p) = body["path"].as_str() else {
                return err_response(400, "path is required");
            };
            let safe_path = match sanitize_disk_path(p, &["mforge"]) {
                Ok(sp) => sp,
                Err(e) => return err_response(400, e),
            };
            match std::fs::read(&safe_path).and_then(|b| {
                io::import_mforge_bytes(&b)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))
            }) {
                Ok(mut mol) => {
                    mol.source_path = Some(safe_path.to_string_lossy().to_string());
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.bus.replace_document(mol);
                    json_response(200, &json!({ "ok": true, "document": st.doc_summary() }))
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }
        _ => err_response(404, format!("unknown endpoint: {path}")),
    }
}
