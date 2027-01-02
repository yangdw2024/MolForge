//! HTTP routes group: `edit`.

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

const MAX_EDIT_COORDINATE: f64 = 1.0e6;
const MAX_RING_SIZE: u64 = 8;
const MAX_CHAIN_LENGTH: u64 = 64;

fn parse_u32(value: &Value, field: &str) -> Result<u32, String> {
    value[field]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| format!("{field} must be an unsigned 32-bit integer"))
}

fn finite_coordinate(value: f64) -> bool {
    value.is_finite() && value.abs() <= MAX_EDIT_COORDINATE
}

fn parse_vec2(value: &Value) -> Option<[f64; 2]> {
    let arr = value.as_array()?;
    if arr.len() < 2 {
        return None;
    }
    let result = [arr[0].as_f64()?, arr[1].as_f64()?];
    result.iter().all(|v| finite_coordinate(*v)).then_some(result)
}

fn parse_object_vec2(value: &Value) -> Option<[f64; 2]> {
    let object = value.as_object()?;
    let result = [object.get("x")?.as_f64()?, object.get("y")?.as_f64()?];
    result.iter().all(|v| finite_coordinate(*v)).then_some(result)
}

fn parse_edit_vec3(value: &Value) -> Option<[f64; 3]> {
    let result = crate::state::parse_vec3(value)?;
    result.iter().all(|v| finite_coordinate(*v)).then_some(result)
}

fn parse_element(body: &Value, required: bool) -> Result<u8, String> {
    let has_element = body.get("atomic_num").is_some()
        || body.get("z").is_some()
        || body.get("symbol").is_some();
    if !has_element {
        return if required { Err("element is required".into()) } else { Ok(6) };
    }
    let z = body["atomic_num"]
        .as_u64()
        .or_else(|| body["z"].as_u64())
        .and_then(|v| u8::try_from(v).ok())
        .or_else(|| body["symbol"].as_str().and_then(elements::by_symbol).map(|e| e.z));
    let z = z.ok_or_else(|| "invalid element symbol or atomic number".to_string())?;
    if elements::by_z(z).is_none() {
        return Err(format!("unknown element Z={z}"));
    }
    Ok(z)
}


pub fn handle(
    method: Method,
    path: &str,
    req: &mut Request,
    state: &Arc<Mutex<AppState>>,
) -> HttpResponse {
    match (method, path) {
        (Method::Post, "/api/edit/clean_3d") => {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let positions = python_worker::clean_3d_via_worker(st.python_exe.as_deref(), &st.bus.mol);
            if !positions.is_empty() {
                let _ = st.bus.execute(EditCommand::ApplyGeometry { positions });
            }
            json_response(200, &json!({
                "ok": true,
                "message": "3D 几何优化完成",
                "document": st.doc_summary()
            }))
        }
        (Method::Post, "/api/edit/undo") => {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            st.bus.undo();
            json_response(200, &json!({ "ok": true, "document": st.doc_summary() }))
        }
        (Method::Post, "/api/edit/redo") => {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            st.bus.redo();
            json_response(200, &json!({ "ok": true, "document": st.doc_summary() }))
        }
        (Method::Post, "/api/edit/add_atom") => {
            let body = parse_json_body!(req);
            let z = match parse_element(&body, false) {
                Ok(z) => z,
                Err(e) => return err_response(400, e),
            };
            let pos = body.get("pos").and_then(parse_edit_vec3)
                .or_else(|| {
                    let p = parse_object_vec2(&body["pos_2d"])
                        .or_else(|| parse_vec2(&body["pos_2d"]))?;
                    Some([p[0], p[1], 0.0])
                })
                .unwrap_or_else(|| if body.get("pos").is_none() && body.get("pos_2d").is_none() {
                    [0.0, 0.0, 0.0]
                } else {
                    [f64::NAN, f64::NAN, f64::NAN]
                });
            if !pos.iter().all(|v| finite_coordinate(*v)) {
                return err_response(400, "pos coordinates must be finite and bounded");
            }
            let bond_to = match body.get("bond_to") {
                Some(_) => match parse_u32(&body, "bond_to") { Ok(v) => Some(v), Err(e) => return err_response(400, e) },
                None => None,
            };
            let bond_order = match body.get("bond_order") {
                Some(v) => match v.as_u64().and_then(|n| u8::try_from(n).ok()).filter(|n| (1..=3).contains(n)) {
                    Some(v) => v,
                    None => return err_response(400, "bond_order must be 1/2/3"),
                },
                None => 1,
            };
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::AddAtom {
                z,
                pos,
                pos2: [pos[0], pos[1]],
                bond_to,
                bond_order,
            }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/add_bond") => {
            let body = parse_json_body!(req);
            let a = body.get("atom_a").or_else(|| body.get("a")).and_then(|v| v.as_u64()).and_then(|v| u32::try_from(v).ok());
            let b = body.get("atom_b").or_else(|| body.get("b")).and_then(|v| v.as_u64()).and_then(|v| u32::try_from(v).ok());
            let (Some(a), Some(b)) = (a, b) else {
                return err_response(400, "atom_a and atom_b required");
            };
            if a == b { return err_response(400, "cannot bond an atom to itself"); }
            let order = match body.get("order") {
                Some(v) => match v.as_u64().and_then(|n| u8::try_from(n).ok()).filter(|n| (1..=3).contains(n)) {
                    Some(v) => v, None => return err_response(400, "order must be 1/2/3")
                },
                None => 1,
            };
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::AddBond {
                a,
                b,
                order,
            }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/delete_bond") => {
            let body = parse_json_body!(req);
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let pair = if body.get("bond_id").is_some() {
                let Some(bid) = body["bond_id"].as_u64().and_then(|v| u32::try_from(v).ok()) else {
                    return err_response(400, "bond_id must be an unsigned 32-bit integer");
                };
                st.bus.mol.bond(bid).map(|b| (b.a, b.b))
            } else {
                body["a"].as_u64().and_then(|a| u32::try_from(a).ok())
                    .zip(body["b"].as_u64().and_then(|b| u32::try_from(b).ok()))
            };
            let Some((a, b)) = pair else {
                return err_response(400, "bond_id or (a, b) required");
            };
            match st.bus.execute(EditCommand::DeleteBond { a, b }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/cycle_bond_order") => {
            let body = parse_json_body!(req);
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let pair = if let Some(bid) = body["bond_id"].as_u64() {
                st.bus.mol.bond(bid as u32).map(|b| (b.a, b.b))
            } else {
                body["a"].as_u64().zip(body["b"].as_u64()).map(|(a, b)| (a as u32, b as u32))
            };
            let Some((a, b)) = pair else {
                return err_response(400, "bond_id or (a, b) required");
            };
            match st.bus.execute(EditCommand::CycleBondOrder { a, b }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/change_element") => {
            let body = parse_json_body!(req);
            let Some(id) = body["atom_id"].as_u64().or_else(|| body["id"].as_u64()).and_then(|v| u32::try_from(v).ok()) else {
                return err_response(400, "atom_id required");
            };
            let new_z = match parse_element(&body, true) { Ok(z) => z, Err(e) => return err_response(400, e) };
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::ChangeElement {
                id,
                new_z,
            }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/move_atom") => {
            let body = parse_json_body!(req);
            let Some(id) = body["atom_id"].as_u64().or_else(|| body["id"].as_u64()) else {
                return err_response(400, "atom_id required");
            };
            // 2D 画布拖拽载荷 {pos_2d:{x,y}} / {pos2:[x,y]}：只改布局，不碰 3D
            let pos2 = body.get("pos_2d").and_then(parse_object_vec2)
                .or_else(|| body.get("pos2").and_then(parse_vec2));
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(p2) = pos2 {
                return match st.bus.execute(EditCommand::MoveAtom2D {
                    id: id as u32,
                    new_pos2: p2,
                }) {
                    Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                    Err(e) => err_response(400, e.to_string()),
                };
            }
            let Some(pos) = body.get("pos").and_then(parse_edit_vec3) else {
                return err_response(400, "pos [x,y,z] or pos_2d {x,y} required");
            };
            match st.bus.execute(EditCommand::MoveAtom {
                id: id as u32,
                new_pos: pos,
                new_pos2: None,
            }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/add_ring") => {
            let body = parse_json_body!(req);
            let size = match body.get("size") {
                None => 6,
                Some(v) => match v.as_u64().filter(|n| (3..=MAX_RING_SIZE).contains(n)) {
                    Some(v) => v as u8,
                    None => return err_response(400, "ring size must be between 3 and 8"),
                },
            };
            let aromatic = body["aromatic"].as_bool().unwrap_or(true);
            let attach_to = match body.get("attach_to") {
                Some(_) => match parse_u32(&body, "attach_to") { Ok(v) => Some(v), Err(e) => return err_response(400, e) },
                None => None,
            };
            // center 兼容 3D [x,y,z] 与前端 2D 载荷 center_2d {x,y}/[x,y]
            let center = body.get("center").and_then(parse_edit_vec3)
                .or_else(|| {
                    body["center_2d"].as_object().and_then(|o| {
                        Some([o.get("x")?.as_f64()?, o.get("y")?.as_f64()?, 0.0])
                    })
                })
                .or_else(|| {
                    body["center_2d"].as_array().and_then(|a| {
                        if a.len() >= 2 {
                            let p = [a[0].as_f64()?, a[1].as_f64()?];
                            p.iter().all(|v| finite_coordinate(*v)).then_some([p[0], p[1], 0.0])
                        } else {
                            None
                        }
                    })
                })
                .unwrap_or_else(|| if body.get("center").is_none() && body.get("center_2d").is_none() {
                    [0.0, 0.0, 0.0]
                } else {
                    [f64::NAN, f64::NAN, f64::NAN]
                });
            if !center.iter().all(|v| finite_coordinate(*v)) {
                return err_response(400, "ring center coordinates must be finite and bounded");
            }
            // hetero: {"0": 16, ...} 环内序号 -> 原子序数（噻吩/吡咯/呋喃等）
            let hetero: Vec<(usize, u8)> = body["hetero"]
                .as_object()
                .map(|o| {
                    o.iter()
                        .filter_map(|(k, v)| {
                            Some((k.parse::<usize>().ok()?, v.as_u64()? as u8))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::AddRing {
                size,
                aromatic,
                attach_to,
                center,
                hetero,
            }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/set_bond_order") => {
            let body = parse_json_body!(req);
            let order = body["order"].as_u64().unwrap_or(0) as u8;
            if !(1..=4).contains(&order) {
                return err_response(400, "order must be 1/2/3/4(aromatic)");
            }
            let pair = if let Some(bid) = body["bond_id"].as_u64().and_then(|v| u32::try_from(v).ok()) {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                st.bus.mol.bonds.iter().find(|b| b.id == bid).map(|b| (b.a, b.b))
            } else {
                let a = body["a"].as_u64().or_else(|| body["atom_a"].as_u64());
                let b = body["b"].as_u64().or_else(|| body["atom_b"].as_u64());
                match (a, b) {
                    (Some(a), Some(b)) => match (u32::try_from(a), u32::try_from(b)) {
                        (Ok(a), Ok(b)) => Some((a, b)),
                        _ => None,
                    },
                    _ => None,
                }
            };
            let Some((a, b)) = pair else {
                return err_response(400, "bond_id or (a, b) required");
            };
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::SetBondOrder { a, b, order }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/insert_fragment") => {
            let body = parse_json_body!(req);
            let frag_id = body["fragment_id"].as_str().unwrap_or("").trim().to_ascii_lowercase();
            let anchor_atom_id = match body.get("anchor_atom_id") {
                Some(_) => match parse_u32(&body, "anchor_atom_id") { Ok(v) => Some(v), Err(e) => return err_response(400, e) },
                None => None,
            };
            let attach = body["attach_to_existing"].as_bool().unwrap_or(true);

            let catalog = presets::fragment_catalog();
            let spec = catalog.iter().find(|f| f.id.to_ascii_lowercase() == frag_id);

            let Some(spec) = spec else {
                return err_response(404, format!("未找到基团/片段: {frag_id}"));
            };

            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let mut offset = [0.0, 0.0, 0.0];
            let mut attach_target = None;

            if let Some(anchor_id) = anchor_atom_id {
                if let Some(target) = st.bus.mol.atom(anchor_id) {
                    attach_target = Some(anchor_id);
                    let mut dir = [1.45, 0.0, 0.0];
                    let neighbors: Vec<[f64; 3]> = st.bus.mol.bonds.iter()
                        .filter_map(|b| {
                            if b.a == anchor_id { st.bus.mol.atom(b.b).map(|a| a.pos) }
                            else if b.b == anchor_id { st.bus.mol.atom(b.a).map(|a| a.pos) }
                            else { None }
                        })
                        .collect();
                    if !neighbors.is_empty() {
                        let mut sum_v = [0.0, 0.0, 0.0];
                        for nb in &neighbors {
                            sum_v[0] += target.pos[0] - nb[0];
                            sum_v[1] += target.pos[1] - nb[1];
                            sum_v[2] += target.pos[2] - nb[2];
                        }
                        let len = (sum_v[0]*sum_v[0] + sum_v[1]*sum_v[1] + sum_v[2]*sum_v[2]).sqrt();
                        if len > 0.01 {
                            dir = [sum_v[0] / len * 1.48, sum_v[1] / len * 1.48, sum_v[2] / len * 1.48];
                        }
                    }
                    offset = [target.pos[0] + dir[0], target.pos[1] + dir[1], target.pos[2] + dir[2]];
                }
            } else if !st.bus.mol.atoms.is_empty() {
                let max_x = st.bus.mol.atoms.iter().map(|a| a.pos[0]).fold(f64::NEG_INFINITY, f64::max);
                offset = [max_x + 3.0, 0.0, 0.0];
            }

            let atoms: Vec<(u8, [f64; 3], [f64; 2])> = spec.atoms.iter().map(|&(z, p)| {
                let shifted = [p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]];
                (z, shifted, [shifted[0], shifted[1]])
            }).collect();

            let prev_atoms_count = st.bus.mol.atoms.len();
            match st.bus.execute(EditCommand::InsertFragment {
                atoms,
                bonds: spec.bonds.clone(),
            }) {
                Ok(_) => {
                    if attach && st.bus.mol.atoms.len() > prev_atoms_count {
                        if let Some(target_id) = attach_target {
                            let new_anchor = st.bus.mol.atoms[prev_atoms_count].id;
                            let _ = st.bus.execute(EditCommand::AddBond {
                                a: target_id,
                                b: new_anchor,
                                order: 1,
                            });
                        }
                    }
                    json_response(200, &json!({
                        "ok": true,
                        "message": format!("已成功插入基团: {}", spec.label),
                        "document": st.doc_summary()
                    }))
                }
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/delete_atoms") => {
            let body = parse_json_body!(req);
            // 兼容前端 {atom_ids:[…]} 与历史 {ids:[…]} 两种载荷
            let ids: Vec<u32> = body["ids"]
                .as_array()
                .or_else(|| body["atom_ids"].as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_u64().and_then(|x| u32::try_from(x).ok())).collect())
                .unwrap_or_default();
            if ids.is_empty() {
                return err_response(400, "ids / atom_ids 不能为空（拒绝静默无操作）");
            }
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            if ids.iter().any(|id| st.bus.mol.atom(*id).is_none()) {
                return err_response(400, "ids contains an out-of-bounds atom id");
            }
            match st.bus.execute(EditCommand::DeleteAtoms { ids }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/delete_indices") => {
            let body = parse_json_body!(req);
            let indices: Vec<usize> = body["indices"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|v| v.as_u64().map(|x| x as usize)).collect())
                .unwrap_or_default();
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            let ids: Vec<u32> = indices
                .iter()
                .filter_map(|&idx| st.bus.mol.atoms.get(idx).map(|a| a.id))
                .collect();
            match st.bus.execute(EditCommand::DeleteAtoms { ids }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/set_charge_spin") => {
            let body = parse_json_body!(req);
            let charge = body["charge"].as_i64().and_then(|v| i32::try_from(v).ok());
            let multiplicity = body["multiplicity"].as_u64().and_then(|v| u32::try_from(v).ok());
            if body.get("charge").is_some() && charge.is_none() {
                return err_response(400, "charge must be a signed 32-bit integer");
            }
            if body.get("multiplicity").is_some()
                && !matches!(multiplicity, Some(1..=32))
            {
                return err_response(400, "multiplicity must be between 1 and 32");
            }
            if let Some(charge) = charge {
                if !(-100..=100).contains(&charge) { return err_response(400, "charge out of range [-100, 100]"); }
            }
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::SetChargeSpin {
                charge,
                multiplicity,
            }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/set_atom_charge") => {
            let body = parse_json_body!(req);
            let Some(id) = body["atom_id"].as_u64().or_else(|| body["id"].as_u64()) else {
                return err_response(400, "atom_id required");
            };
            let Some(charge) = body["charge"].as_i64().map(|v| v as i32) else {
                return err_response(400, "charge (integer) required");
            };
            if !(-4..=4).contains(&charge) {
                return err_response(400, "charge out of range [-4, 4]");
            }
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::SetAtomCharge {
                id: id as u32,
                charge,
            }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/set_bond_stereo") => {
            let body = parse_json_body!(req);
            let stereo = body["stereo"]
                .as_str()
                .map(molforge_core::model::BondStereo::from_str_loose)
                .unwrap_or(molforge_core::model::BondStereo::None);
            let pair = if let Some(bid) = body["bond_id"].as_u64() {
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                st.bus.mol.bond(bid as u32).map(|b| (b.a, b.b))
            } else {
                body["a"].as_u64().or_else(|| body["atom_a"].as_u64())
                    .zip(body["b"].as_u64().or_else(|| body["atom_b"].as_u64()))
                    .map(|(a, b)| (a as u32, b as u32))
            };
            let Some((a, b)) = pair else {
                return err_response(400, "bond_id or (a, b) required");
            };
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::SetBondStereo { a, b, stereo }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/set_atom_props_2d") => {
            let body = parse_json_body!(req);
            let Some(id) = body["atom_id"].as_u64().or_else(|| body["id"].as_u64()) else {
                return err_response(400, "atom_id required");
            };
            let label_override = body["label_override"]
                .as_str()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let attachment_point = body["attachment_point"].as_u64().map(|v| v as u8);
            let lock_2d = body["lock_2d"].as_bool().unwrap_or(false);
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::SetAtomProps2D {
                id: id as u32,
                label_override,
                attachment_point,
                lock_2d,
            }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/move_atoms_2d") => {
            let body = parse_json_body!(req);
            let Some(items) = body["moves"].as_array() else {
                return err_response(400, "moves array required");
            };
            if items.is_empty() {
                return err_response(400, "moves array required");
            }
            let mut moves = Vec::with_capacity(items.len());
            for item in items {
                let Some(id) = item["atom_id"].as_u64().or_else(|| item["id"].as_u64()).and_then(|v| u32::try_from(v).ok()) else {
                    return err_response(400, "every move requires a valid atom id");
                };
                let p = if item.get("x2").is_some() || item.get("y2").is_some() {
                    item["x2"].as_f64().zip(item["y2"].as_f64())
                } else {
                    parse_vec2(&item["pos2"]).map(|p| (p[0], p[1]))
                };
                let Some((x, y)) = p else {
                    return err_response(400, "every move requires finite x2/y2 or pos2");
                };
                if !finite_coordinate(x) || !finite_coordinate(y) {
                    return err_response(400, "move coordinates must be finite and bounded");
                }
                moves.push((id, [x, y]));
            }
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            if moves.iter().any(|(id, _)| st.bus.mol.atom(*id).is_none()) {
                return err_response(400, "moves contains an out-of-bounds atom id");
            }
            match st.bus.execute(EditCommand::MoveAtoms2D { moves }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/add_chain") => {
            let body = parse_json_body!(req);
            let start_atom = body["start_atom"].as_u64().map(|v| v as u32);
            let origin = body.get("origin").and_then(parse_vec2).unwrap_or([0.0, 0.0]);
            let angle_rad = body["angle_rad"].as_f64().unwrap_or(0.0);
            let length = body["length"].as_u64().unwrap_or(6);
            let bond_len = body["bond_len"].as_f64().unwrap_or(1.50);
            if !origin.iter().all(|v| finite_coordinate(*v)) || !angle_rad.is_finite()
                || !bond_len.is_finite() || !(0.2..=1.0e4).contains(&bond_len)
                || !(1..=MAX_CHAIN_LENGTH).contains(&length)
            { return err_response(400, "invalid chain origin, angle, bond length, or length"); }
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::AddChain {
                start_atom,
                origin,
                angle_rad,
                length: length as usize,
                bond_len,
            }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/duplicate_selection") => {
            let body = parse_json_body!(req);
            let ids: Vec<u32> = body["atom_ids"]
                .as_array()
                .or_else(|| body["ids"].as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_u64().and_then(|x| u32::try_from(x).ok())).collect())
                .unwrap_or_default();
            let offset_2d = body["offset_2d"]
                .as_array()
                .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))
                .unwrap_or([2.0, -1.5]);
            if !offset_2d.iter().all(|v| finite_coordinate(*v)) { return err_response(400, "offset_2d must be finite and bounded"); }
            if ids.is_empty() {
                return err_response(400, "atom_ids required");
            }
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            if ids.iter().any(|id| st.bus.mol.atom(*id).is_none()) {
                return err_response(400, "atom_ids contains an out-of-bounds atom id");
            }
            match st.bus.execute(EditCommand::DuplicateSelection { ids, offset_2d }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        (Method::Post, "/api/edit/annotation") => {
            let body = parse_json_body!(req);
            let action = body["action"].as_str().unwrap_or("add");
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match action {
                "delete" => {
                    let Some(id) = body["id"].as_u64().map(|v| v as u32) else {
                        return err_response(400, "annotation id required");
                    };
                    match st.bus.execute(EditCommand::DeleteAnnotation { id }) {
                        Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                        Err(e) => err_response(400, e.to_string()),
                    }
                }
                "update" => {
                    let ann: molforge_core::model::CanvasAnnotation = match serde_json::from_value(body["annotation"].clone()) {
                        Ok(a) => a,
                        Err(e) => return err_response(400, format!("invalid annotation: {e}")),
                    };
                    match st.bus.execute(EditCommand::UpdateAnnotation { annotation: ann }) {
                        Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                        Err(e) => err_response(400, e.to_string()),
                    }
                }
                _ => {
                    let ann: molforge_core::model::CanvasAnnotation = match serde_json::from_value(body["annotation"].clone()) {
                        Ok(a) => a,
                        Err(e) => return err_response(400, format!("invalid annotation: {e}")),
                    };
                    match st.bus.execute(EditCommand::AddAnnotation { annotation: ann }) {
                        Ok(_) => json_response(200, &json!({ "ok": true, "document": st.doc_summary() })),
                        Err(e) => err_response(400, e.to_string()),
                    }
                }
            }
        }

        (Method::Post, "/api/edit/set_style_2d") => {
            let body = parse_json_body!(req);
            let style = body["style"]
                .as_str()
                .map(molforge_core::model::StylePreset2D::from_str_loose)
                .unwrap_or_default();
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.bus.execute(EditCommand::SetStyle2D { style }) {
                Ok(_) => json_response(200, &json!({ "ok": true, "style_2d": style.as_str(), "metrics": style.metrics(), "document": st.doc_summary() })),
                Err(e) => err_response(400, e.to_string()),
            }
        }

        _ => err_response(404, format!("unknown endpoint: {path}")),
    }
}
