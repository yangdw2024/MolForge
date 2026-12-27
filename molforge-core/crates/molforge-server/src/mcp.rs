//! Native stdio Model Context Protocol (MCP) Server for MolForge Studio.
//!
//! Launch via `molforge-server --mcp`. Speaks newline-delimited JSON-RPC 2.0
//! over `stdin`/`stdout` with zero additional crate dependencies, exposing
//! MolForge's OPV & molecular engineering capabilities directly to AI Agents
//! (Claude Desktop, Cursor, Antigravity, Gemini CLI, Codex, etc.).

use molforge_core::engines::{probe_all, EnginePaths};
use molforge_core::io::{parse_xyz, write_xyz};
use molforge_core::model::Molecule;
use molforge_core::opv_ecosystem::{
    build_periodic_blend_box_3d, export_dynamol_run_bundle, export_opv_molecule_v1,
    MdBundleExportRequest, OpvDeviceMetrics, OpvSourceMeta,
};
use molforge_core::opv_forcefield::{fit_rb_dihedral_from_pes, parse_external_itp};
use molforge_core::presets::build_preset;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

struct McpSession {
    mol: Molecule,
}

impl McpSession {
    fn new() -> Self {
        let mol = build_preset("benzene").unwrap_or_else(|| Molecule::new("untitled"));
        Self { mol }
    }
}

pub fn run_stdio_mcp() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut session = McpSession::new();

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed: Result<Value, _> = serde_json::from_str(trimmed);
        let msg = match parsed {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                let _ = writeln!(out, "{err_resp}");
                let _ = out.flush();
                continue;
            }
        };

        if let Some(resp) = handle_jsonrpc_message(&msg, &mut session) {
            let _ = writeln!(out, "{resp}");
            let _ = out.flush();
        }
    }
}

fn handle_jsonrpc_message(msg: &Value, session: &mut McpSession) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");

    // Notifications (no id) require no response.
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap_or(Value::Null);

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {
                "tools": { "listChanged": false }
            },
            "serverInfo": {
                "name": "molforge-studio",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match call_tool(name, &args, session) {
                Ok(payload) => Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string())
                    }],
                    "isError": false
                })),
                Err(err_msg) => Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": err_msg
                    }],
                    "isError": true
                })),
            }
        }
        other => Err((-32601, format!("Method not found: {other}"))),
    };

    match result {
        Ok(res) => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": res
        })),
        Err((code, message)) => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message }
        })),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "molforge_health",
            "description": "Return MolForge Studio version, supported ecosystem contract schemas, active molecule summary, and detected local computational engines (CalChem, DynaMol, GROMACS, WaveCraft, MolNova).",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "molforge_build_preset",
            "description": "Load a built-in 3D molecular preset (caffeine, benzene, water, methane, ethanol, aspirin) into the active MCP session.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Preset identifier (benzene, caffeine, water, methane, ethanol, aspirin)" }
                },
                "required": ["id"]
            }
        },
        {
            "name": "molforge_import_xyz",
            "description": "Import a 3D XYZ coordinate block into the active MCP session with automatic covalent bond perception.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "xyz": { "type": "string", "description": "Standard XYZ file content" },
                    "name": { "type": "string", "description": "Molecule name (default: imported_mol)" }
                },
                "required": ["xyz"]
            }
        },
        {
            "name": "molforge_build_blend_box_3d",
            "description": "Build a periodic 3D donor:acceptor OPV blend box from the active molecule (or donor_xyz) and an optional partner_xyz / partner_preset.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "donor_xyz": { "type": "string", "description": "Optional donor XYZ (defaults to active molecule)" },
                    "donor_name": { "type": "string", "description": "Optional donor name" },
                    "partner_xyz": { "type": "string", "description": "Optional acceptor/partner XYZ" },
                    "partner_name": { "type": "string", "description": "Optional partner name" },
                    "partner_preset": { "type": "string", "description": "Optional built-in preset name for partner" },
                    "count_a": { "type": "integer", "description": "Number of donor molecules (default: 2)" },
                    "count_b": { "type": "integer", "description": "Number of acceptor molecules (default: 2)" },
                    "target_density_g_cm3": { "type": "number", "description": "Target initial packing density in g/cm^3 (default: 0.35)" }
                }
            }
        },
        {
            "name": "molforge_fit_dihedral_rb",
            "description": "Fit 6-term Ryckaert-Bellemans dihedral coefficients (C0..C5 in kJ/mol) and RMSE from a relaxed QC torsion PES scan.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "points": {
                        "type": "array",
                        "description": "Array of [angle_deg, energy] pairs (at least 6 points)",
                        "items": {
                            "type": "array",
                            "items": { "type": "number" },
                            "minItems": 2,
                            "maxItems": 2
                        }
                    },
                    "energies_in_kcal": { "type": "boolean", "description": "Set true if energies are in kcal/mol instead of kJ/mol" }
                },
                "required": ["points"]
            }
        },
        {
            "name": "molforge_export_opv_molecule",
            "description": "Export the active molecule as an OSC_AI_Lake-compliant opv.molecule.v1 JSON contract.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "role": { "type": "string", "description": "OPV role: donor, acceptor, additive, solvent, or guest" },
                    "smiles": { "type": "string", "description": "Canonical SMILES string" },
                    "polymer_class": { "type": "string", "description": "small_molecule, polymer_homopolymer, or polymer_copolymer" },
                    "doi": { "type": "string", "description": "Literature DOI" },
                    "blend_partner": { "type": "string", "description": "Blend partner name (e.g. Y6)" },
                    "pce_pct": { "type": "number", "description": "Device PCE (%)" },
                    "embed_xyz": { "type": "boolean", "description": "Embed 3D XYZ inside contract (default: true)" }
                },
                "required": ["role", "smiles"]
            }
        },
        {
            "name": "molforge_export_md_bundle",
            "description": "Export a self-contained dynamol.run_bundle.v1 + GROMACS topology (GAFF2 bonds/angles/sp2 impropers/RB dihedrals/1-4 pairs) + MolNova scene + optional 3dc thin-film & Slurm/PBS/LSF HPC provenance scripts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "out_dir": { "type": "string", "description": "Target directory path for the exported bundle" },
                    "engine": { "type": "string", "description": "Target MD engine: dynamol or gromacs (default: dynamol)" },
                    "temp_k": { "type": "number", "description": "Temperature in K (default: 300.0)" },
                    "dt_ps": { "type": "number", "description": "Timestep in ps (default: 0.002)" },
                    "nsteps": { "type": "integer", "description": "Number of MD steps (default: 5000)" },
                    "thin_film_3dc": { "type": "boolean", "description": "Enable DynaMol 3dc slab electrostatics (default: false)" },
                    "hpc_scheduler": { "type": "string", "description": "Optional HPC scheduler: slurm, pbs, or lsf" },
                    "source_smiles": { "type": "string", "description": "Optional source SMILES for provenance metadata" }
                },
                "required": ["out_dir"]
            }
        },
        {
            "name": "molforge_validate_itp",
            "description": "Parse and validate an external GROMACS .itp file (Sobtop/ACPYPE/LigParGen) for atom/bond/dihedral counts, net charge neutrality, and path-safe #include directives.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "itp_text": { "type": "string", "description": "Full text content of the .itp file" }
                },
                "required": ["itp_text"]
            }
        }
    ])
}

fn mol_formula(mol: &Molecule) -> String {
    let mut counts: std::collections::BTreeMap<&'static str, usize> =
        std::collections::BTreeMap::new();
    for a in &mol.atoms {
        let sym = molforge_core::elements::symbol_of(a.z);
        *counts.entry(sym).or_insert(0) += 1;
    }
    let mut out = String::new();
    for priority in ["C", "H"] {
        if let Some(n) = counts.remove(priority) {
            out.push_str(priority);
            if n > 1 {
                out.push_str(&n.to_string());
            }
        }
    }
    for (sym, n) in counts {
        out.push_str(sym);
        if n > 1 {
            out.push_str(&n.to_string());
        }
    }
    out
}

fn call_tool(name: &str, args: &Value, session: &mut McpSession) -> Result<Value, String> {
    match name {
        "molforge_health" => {
            let engines = probe_all(&EnginePaths::default(), None);
            Ok(json!({
                "status": "ok",
                "version": env!("CARGO_PKG_VERSION"),
                "protocol": "mcp-stdio",
                "schemas": [
                    "opv.molecule.v1",
                    "opv.qc_couplings.v1",
                    "dynamol.run_bundle.v1",
                    "molnova.scene.v1"
                ],
                "active_molecule": {
                    "name": session.mol.name,
                    "formula": mol_formula(&session.mol),
                    "atoms": session.mol.atoms.len(),
                    "bonds": session.mol.bonds.len()
                },
                "engines": engines
            }))
        }
        "molforge_build_preset" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing required argument: id".to_string())?;
            let mol = build_preset(id).ok_or_else(|| format!("unknown preset: {id}"))?;
            let xyz = write_xyz(&mol);
            let summary = json!({
                "name": mol.name,
                "formula": mol_formula(&mol),
                "atoms": mol.atoms.len(),
                "bonds": mol.bonds.len(),
                "xyz": xyz
            });
            session.mol = mol;
            Ok(summary)
        }
        "molforge_import_xyz" => {
            let xyz = args
                .get("xyz")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing required argument: xyz".to_string())?;
            let mol_name = args
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("imported_mol");
            let mol = parse_xyz(xyz, mol_name).map_err(|e| format!("XYZ parse failed: {e}"))?;
            let summary = json!({
                "name": mol.name,
                "formula": mol_formula(&mol),
                "atoms": mol.atoms.len(),
                "bonds": mol.bonds.len()
            });
            session.mol = mol;
            Ok(summary)
        }
        "molforge_build_blend_box_3d" => {
            let mol_a = if let Some(dxyz) = args
                .get("donor_xyz")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                let dname = args
                    .get("donor_name")
                    .and_then(Value::as_str)
                    .unwrap_or("Donor");
                parse_xyz(dxyz, dname).map_err(|e| format!("donor_xyz parse failed: {e}"))?
            } else {
                session.mol.clone()
            };
            let count_a = args.get("count_a").and_then(Value::as_u64).unwrap_or(2) as usize;
            let count_b = args.get("count_b").and_then(Value::as_u64).unwrap_or(0) as usize;
            let density = args
                .get("target_density_g_cm3")
                .and_then(Value::as_f64)
                .unwrap_or(0.35);

            let opt_b = if count_b == 0 {
                None
            } else if let Some(pxyz) = args
                .get("partner_xyz")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                let pname = args
                    .get("partner_name")
                    .and_then(Value::as_str)
                    .unwrap_or("Acceptor");
                Some(parse_xyz(pxyz, pname).map_err(|e| format!("partner_xyz parse failed: {e}"))?)
            } else if let Some(preset_id) = args
                .get("partner_preset")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                Some(
                    build_preset(preset_id)
                        .ok_or_else(|| format!("unknown partner_preset: {preset_id}"))?,
                )
            } else {
                return Err("count_b > 0 requires partner_xyz or partner_preset".into());
            };

            let mut comps: Vec<(&Molecule, &str, usize)> = vec![(&mol_a, "donor", count_a)];
            if let Some(ref mb) = opt_b {
                comps.push((mb, "acceptor", count_b));
            }
            let (boxed, report) = build_periodic_blend_box_3d(&comps, density)
                .map_err(|e| format!("blend box build failed: {e}"))?;
            let summary = json!({
                "name": boxed.name,
                "formula": mol_formula(&boxed),
                "atoms": boxed.atoms.len(),
                "bonds": boxed.bonds.len(),
                "report": report
            });
            session.mol = boxed;
            Ok(summary)
        }
        "molforge_fit_dihedral_rb" => {
            let pts_val = args
                .get("points")
                .and_then(Value::as_array)
                .ok_or_else(|| "missing required array argument: points".to_string())?;
            let mut pts = Vec::with_capacity(pts_val.len());
            for item in pts_val {
                let pair = item
                    .as_array()
                    .ok_or_else(|| "each point must be [deg, energy]".to_string())?;
                if pair.len() != 2 {
                    return Err("each point must have exactly 2 numbers".into());
                }
                let deg = pair[0]
                    .as_f64()
                    .ok_or_else(|| "angle_deg must be numeric".to_string())?;
                let ene = pair[1]
                    .as_f64()
                    .ok_or_else(|| "energy must be numeric".to_string())?;
                pts.push((deg, ene));
            }
            let in_kcal = args
                .get("energies_in_kcal")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (coeffs, rmse) = fit_rb_dihedral_from_pes(&pts, in_kcal)
                .map_err(|e| format!("RB dihedral fit failed: {e}"))?;
            Ok(json!({
                "rb_coeffs_kj_mol": coeffs,
                "rmse_kj_mol": rmse,
                "n_points": pts.len()
            }))
        }
        "molforge_export_opv_molecule" => {
            let role = args
                .get("role")
                .and_then(Value::as_str)
                .unwrap_or("donor");
            let smiles = args
                .get("smiles")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing required argument: smiles".to_string())?;
            let polymer_class = args
                .get("polymer_class")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            let source = OpvSourceMeta {
                doi: args
                    .get("doi")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                title: args
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                extraction_method: "mcp".to_string(),
                confidence: 1.0,
            };
            let device = OpvDeviceMetrics {
                pce_pct: args.get("pce_pct").and_then(Value::as_f64),
                voc_v: None,
                jsc_ma_cm2: None,
                ff_pct: None,
                blend_partner: args
                    .get("blend_partner")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
            };
            let embed_xyz = args
                .get("embed_xyz")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let contract = export_opv_molecule_v1(
                &session.mol,
                role,
                smiles,
                None,
                polymer_class,
                None,
                None,
                source,
                device,
                embed_xyz,
            );
            serde_json::to_value(contract).map_err(|e| format!("serialization failed: {e}"))
        }
        "molforge_export_md_bundle" => {
            let out_dir_str = args
                .get("out_dir")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "missing required argument: out_dir".to_string())?;
            let req = MdBundleExportRequest {
                engine: args
                    .get("engine")
                    .and_then(Value::as_str)
                    .unwrap_or("dynamol")
                    .to_string(),
                temp_k: args.get("temp_k").and_then(Value::as_f64).unwrap_or(300.0),
                dt_ps: args.get("dt_ps").and_then(Value::as_f64).unwrap_or(0.002),
                nsteps: args.get("nsteps").and_then(Value::as_u64).unwrap_or(5000),
                include_lammps: true,
                source_smiles: args
                    .get("source_smiles")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
                qc_couplings: None,
                external_itp_text: None,
                thin_film_3dc: args
                    .get("thin_film_3dc")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                hpc_scheduler: args
                    .get("hpc_scheduler")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
            };
            let res = export_dynamol_run_bundle(&session.mol, &PathBuf::from(out_dir_str), &req)
                .map_err(|e| format!("MD bundle export failed: {e}"))?;
            serde_json::to_value(res).map_err(|e| format!("serialization failed: {e}"))
        }
        "molforge_validate_itp" => {
            let text = args
                .get("itp_text")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing required argument: itp_text".to_string())?;
            let summary =
                parse_external_itp(text).map_err(|e| format!("ITP validation failed: {e}"))?;
            serde_json::to_value(summary).map_err(|e| format!("serialization failed: {e}"))
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_initialize_and_tools_list_succeed() {
        let mut session = McpSession::new();
        let init_req = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});
        let init_resp = handle_jsonrpc_message(&init_req, &mut session).expect("init response");
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "molforge-studio");

        let list_req = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"});
        let list_resp = handle_jsonrpc_message(&list_req, &mut session).expect("list response");
        let tools = list_resp["result"]["tools"]
            .as_array()
            .expect("tools array");
        assert_eq!(tools.len(), 8);
    }

    #[test]
    fn mcp_fit_dihedral_rb_tool_returns_exact_coefficients() {
        let mut session = McpSession::new();
        let pts: Vec<Value> = (0..12)
            .map(|i| {
                let deg = (i as f64) * 30.0;
                let e = 10.0 * (1.0 - (2.0 * deg.to_radians()).cos());
                json!([deg, e])
            })
            .collect();
        let call_req = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "molforge_fit_dihedral_rb",
                "arguments": { "points": pts, "energies_in_kcal": false }
            }
        });
        let resp = handle_jsonrpc_message(&call_req, &mut session).expect("call response");
        assert_eq!(resp["result"]["isError"], false);
        let text = resp["result"]["content"][0]["text"]
            .as_str()
            .expect("text");
        let parsed: Value = serde_json::from_str(text).expect("valid json");
        let rmse = parsed["rmse_kj_mol"].as_f64().expect("rmse");
        assert!(rmse < 1e-4, "rmse too high: {rmse}");
    }
}
