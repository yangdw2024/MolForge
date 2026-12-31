//! Native stdio Model Context Protocol (MCP) Server for MolForge Studio.
//!
//! Launch via `molforge-server --mcp`. Speaks newline-delimited JSON-RPC 2.0
//! over `stdin`/`stdout` with zero additional crate dependencies, exposing
//! MolForge's OPV & molecular engineering capabilities directly to AI Agents
//! (Claude Desktop, Cursor, Antigravity, Gemini CLI, Codex, etc.).

use molforge_core::cdxml::{parse_cdxml, write_cdxml, CdxmlExportOptions};
use molforge_core::engines::{probe_all, EnginePaths};
use molforge_core::io::{parse_xyz, write_xyz};
use molforge_core::layout2d::declash_aliphatic_only_2d;
use molforge_core::linter::lint_molecule;
use molforge_core::model::{Molecule, StylePreset2D};
use molforge_core::opv_ecosystem::{
    build_molnova_scene_v1, build_periodic_blend_box_3d, export_dynamol_run_bundle,
    export_opv_molecule_v1, handoff_to_ecosystem_tool, MdBundleExportRequest, OpvDeviceMetrics,
    OpvSourceMeta,
};
use molforge_core::opv_forcefield::{
    fit_rb_dihedral_from_pes, parse_external_itp, run_calchem_cli_couplings, CalchemCliRequest,
};
use molforge_core::polymer::{assemble_polymer_2d, plan_copolymer_ratio};
use molforge_core::presets::build_preset;
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};
use std::path::PathBuf;

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
pub const MAX_MCP_MESSAGE_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_MCP_RESULT_BYTES: usize = 4 * 1024 * 1024;
const MAX_MCP_HEADER_LINES: usize = 32;
const MAX_MCP_HEADER_LINE_BYTES: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum McpProtocol {
    #[default]
    V2024_11_05,
    V2025_06_18,
    V2025_11_25,
}

impl McpProtocol {
    const SUPPORTED: [McpProtocol; 3] = [
        Self::V2024_11_05,
        Self::V2025_06_18,
        Self::V2025_11_25,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::V2024_11_05 => MCP_PROTOCOL_VERSION,
            Self::V2025_06_18 => "2025-06-18",
            Self::V2025_11_25 => "2025-11-25",
        }
    }

    pub fn negotiate(requested: Option<&str>) -> Self {
        let Some(date) = requested.filter(|s| s.len() == 10 && s.is_ascii()) else {
            return Self::default();
        };
        Self::SUPPORTED
            .into_iter()
            .rev()
            .find(|p| p.as_str() <= date)
            .unwrap_or_default()
    }

    pub fn supports_structured_content(self) -> bool {
        self >= Self::V2025_06_18
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireFraming {
    Newline,
    ContentLength,
}

fn mcp_result_limit_bytes() -> usize {
    std::env::var("MOLFORGE_MCP_RESULT_MB")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|&mb| mb > 0)
        .map(|mb| mb.saturating_mul(1024 * 1024).min(MAX_MCP_MESSAGE_BYTES))
        .unwrap_or(DEFAULT_MCP_RESULT_BYTES)
}

fn read_line_bounded<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> io::Result<Option<Result<String, usize>>> {
    let mut raw = Vec::new();
    let limit = (max_bytes as u64).saturating_add(1);
    let n = reader.take(limit).read_until(b'\n', &mut raw)?;
    if n == 0 {
        return Ok(None);
    }
    if raw.len() > max_bytes {
        // Drain until newline or EOF so the stream can recover cleanly.
        if !raw.ends_with(b"\n") {
            let mut sink = Vec::new();
            let _ = reader.read_until(b'\n', &mut sink);
        }
        return Ok(Some(Err(raw.len())));
    }
    match String::from_utf8(raw) {
        Ok(s) => Ok(Some(Ok(s))),
        Err(_) => Err(io::Error::new(io::ErrorKind::InvalidData, "invalid UTF-8")),
    }
}

pub fn read_mcp_frame<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> io::Result<Option<(WireFraming, Result<String, String>)>> {
    loop {
        let first = match read_line_bounded(reader, max_bytes)? {
            None => return Ok(None),
            Some(Err(len)) => {
                return Ok(Some((
                    WireFraming::Newline,
                    Err(format!(
                        "InputTooLarge: MCP line exceeds {max_bytes}-byte cap (saw >= {len} bytes)"
                    )),
                )));
            }
            Some(Ok(line)) => line,
        };
        let trimmed = first.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((hdr, val)) = trimmed.split_once(':') {
            let hdr_l = hdr.trim().to_ascii_lowercase();
            if hdr_l == "content-length" || hdr_l == "content-type" {
                let mut content_length: Option<usize> = if hdr_l == "content-length" {
                    val.trim().parse::<usize>().ok()
                } else {
                    None
                };
                for _ in 0..MAX_MCP_HEADER_LINES {
                    let hline = match read_line_bounded(reader, MAX_MCP_HEADER_LINE_BYTES)? {
                        None => return Ok(None),
                        Some(Err(_)) => {
                            return Ok(Some((
                                WireFraming::ContentLength,
                                Err("Header line exceeds cap".to_string()),
                            )));
                        }
                        Some(Ok(l)) => l,
                    };
                    let ht = hline.trim();
                    if ht.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = ht.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_length = v.trim().parse::<usize>().ok();
                        }
                    }
                }
                let Some(len) = content_length else {
                    return Ok(Some((
                        WireFraming::ContentLength,
                        Err("Missing or invalid Content-Length header".to_string()),
                    )));
                };
                if len > max_bytes {
                    let mut remaining = len;
                    let mut discard = [0u8; 4096];
                    while remaining > 0 {
                        let chunk = remaining.min(discard.len());
                        let got = reader.read(&mut discard[..chunk])?;
                        if got == 0 {
                            break;
                        }
                        remaining -= got;
                    }
                    return Ok(Some((
                        WireFraming::ContentLength,
                        Err(format!(
                            "InputTooLarge: Content-Length {len} exceeds {max_bytes}-byte MCP limit"
                        )),
                    )));
                }
                let mut body = vec![0u8; len];
                reader.read_exact(&mut body)?;
                return match String::from_utf8(body) {
                    Ok(s) => Ok(Some((WireFraming::ContentLength, Ok(s)))),
                    Err(_) => Ok(Some((
                        WireFraming::ContentLength,
                        Err("Invalid UTF-8 in Content-Length payload".to_string()),
                    ))),
                };
            }
        }
        return Ok(Some((WireFraming::Newline, Ok(trimmed.to_string()))));
    }
}

pub fn write_mcp_frame<W: Write>(
    out: &mut W,
    framing: WireFraming,
    payload: &Value,
) -> io::Result<()> {
    let body = serde_json::to_string(payload)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    match framing {
        WireFraming::Newline => {
            writeln!(out, "{body}")?;
        }
        WireFraming::ContentLength => {
            write!(out, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
        }
    }
    out.flush()
}

pub struct McpSession {
    mol: Molecule,
    protocol: McpProtocol,
    result_limit_bytes: usize,
}

impl McpSession {
    pub fn new() -> Self {
        let mol = build_preset("benzene").unwrap_or_else(|| Molecule::new("untitled"));
        Self {
            mol,
            protocol: McpProtocol::default(),
            result_limit_bytes: mcp_result_limit_bytes(),
        }
    }
}

impl Default for McpSession {
    fn default() -> Self {
        Self::new()
    }
}

pub fn run_stdio_mcp() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut out = stdout.lock();
    let mut session = McpSession::new();

    while let Ok(Some((framing, frame_res))) = read_mcp_frame(&mut reader, MAX_MCP_MESSAGE_BYTES) {
        let text = match frame_res {
            Ok(s) => s,
            Err(msg) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32600, "message": msg }
                });
                let _ = write_mcp_frame(&mut out, framing, &err_resp);
                continue;
            }
        };
        let parsed: Result<Value, _> = serde_json::from_str(&text);
        let msg = match parsed {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                let _ = write_mcp_frame(&mut out, framing, &err_resp);
                continue;
            }
        };

        if let Some(resp) = handle_jsonrpc_message(&msg, &mut session) {
            let _ = write_mcp_frame(&mut out, framing, &resp);
        }
    }
}

pub fn handle_jsonrpc_message(msg: &Value, session: &mut McpSession) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");

    // Notifications (no id) require no response.
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap_or(Value::Null);

    let result = match method {
        "initialize" => {
            let requested = msg
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str);
            session.protocol = McpProtocol::negotiate(requested);
            Ok(json!({
                "protocolVersion": session.protocol.as_str(),
                "capabilities": {
                    "tools": { "listChanged": false }
                },
                "serverInfo": {
                    "name": "molforge-studio",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match call_tool(name, &args, session) {
                Ok(payload) => {
                    let rendered = serde_json::to_string_pretty(&payload)
                        .unwrap_or_else(|_| payload.to_string());
                    if rendered.len() > session.result_limit_bytes {
                        let err_json = json!({
                            "code": "OUTPUT_TOO_LARGE",
                            "result_bytes": rendered.len(),
                            "limit_bytes": session.result_limit_bytes,
                            "how_to_fix": "Narrow the query, use molforge_eval to project only needed fields, or raise MOLFORGE_MCP_RESULT_MB (up to 16)."
                        });
                        Ok(json!({
                            "content": [{
                                "type": "text",
                                "text": err_json.to_string()
                            }],
                            "isError": true
                        }))
                    } else if session.protocol.supports_structured_content() {
                        Ok(json!({
                            "content": [{
                                "type": "text",
                                "text": rendered
                            }],
                            "structuredContent": payload,
                            "isError": false
                        }))
                    } else {
                        Ok(json!({
                            "content": [{
                                "type": "text",
                                "text": rendered
                            }],
                            "isError": false
                        }))
                    }
                }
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
            "name": "molforge_eval",
            "description": "Code Mode sandbox: execute a deterministic pure-Rust Rhai script against the active molecule with hard operation/memory caps. Supports 36 host functions across discovery/screening (list_presets, load_preset, mol_info, formula, molecular_weight, geometry_shape, planarity, spin_state, screen_sdf, load_sdf_record, export_sdf_subset), chemistry/topology (lint, validate_chemistry, perceive_aromaticity, stereocenters, check_2d_3d_sync, infer_bonds, ring_count, torsions, declash_2d), and multi-format I/O (import/export XYZ, MOL, PDB, CDXML, MOL2, POSCAR, Gaussian GJF, ORCA, xTB).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "script": { "type": "string", "description": "Rhai script source code to evaluate" },
                    "max_operations": { "type": "integer", "description": "Optional operation fuel cap (default: 500000, max: 2000000)" }
                },
                "required": ["script"]
            }
        },
        {
            "name": "molforge_doctor",
            "description": "Return build fingerprint (git HEAD, target, profile, rustc), MCP protocol & Code Mode capabilities, and detected local engine probes.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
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
        },
        {
            "name": "molforge_lint_2d",
            "description": "Run the 16-class OSC & ChemDraw real-time chemical linter on the active molecule (valence, cis-BDT, [b]-BDD, pendant 3-halo, 3-thienyl, non-2,5 heteroaryl, and 2D clash red dots).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "allowlist": { "type": "array", "items": { "type": "string" }, "description": "Optional issue codes to suppress for intentional control regioisomers" }
                }
            }
        },
        {
            "name": "molforge_declash_2d",
            "description": "Run Aliphatic-Only 2D De-Clash on the active molecule, strictly freezing all ring atoms and conformation locks while rotating acyclic side chains to remove red-dot clashes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "max_passes": { "type": "integer", "description": "Maximum coordinate-descent passes (1-10, default: 6)" }
                }
            }
        },
        {
            "name": "molforge_export_cdxml",
            "description": "Export the active molecule to a publication-grade ChemDraw .cdxml XML string with OscBold/Acs1996/Rsc/Wiley/Angew style presets and automatic multipage WidthPages.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "style": { "type": "string", "description": "Style preset: osc_bold (default), acs1996, rsc, wiley, angew" },
                    "multipage": { "type": "boolean", "description": "Enable automatic horizontal WidthPages pagination (default: true)" }
                }
            }
        },
        {
            "name": "molforge_import_cdxml",
            "description": "Parse a ChemDraw .cdxml XML string into the active MolForge session, preserving 2D coordinates, stereobonds, charges, brackets, arrows, and text captions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cdxml": { "type": "string", "description": "Full .cdxml XML content" },
                    "name": { "type": "string", "description": "Fallback molecule name if absent in CDXML header" }
                },
                "required": ["cdxml"]
            }
        },
        {
            "name": "molforge_assemble_polymer_2d",
            "description": "Assemble a homopolymer (e.g. n=4) or GCD-simplified copolymer (e.g. 95:5 -> 19:1, 85:15 -> 17:3) from the active monomer with strict halogen and MW conservation checks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ratio_a": { "type": "integer", "description": "Unit A count or percentage (default: 4)" },
                    "ratio_b": { "type": "integer", "description": "Unit B count or percentage (0 for homopolymer)" },
                    "add_bracket": { "type": "boolean", "description": "Attach polymer square bracket [ ]n annotation (default: true)" }
                }
            }
        },
        {
            "name": "molforge_run_calchem_couplings",
            "description": "Invoke local CalChem CLI (CALCHEM_BIN or PATH) on the active molecule to compute opv.qc_couplings.v1 (charges, orbital energies, V_ij, and optional .fchk).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "out_dir": { "type": "string", "description": "Output directory path for CalChem artifacts" },
                    "xc": { "type": "string", "description": "DFT functional (default: b3lyp)" },
                    "basis": { "type": "string", "description": "Basis set (default: sto-3g)" },
                    "charge": { "type": "integer", "description": "Molecular net charge (default: 0)" },
                    "multiplicity": { "type": "integer", "description": "Spin multiplicity (default: 1)" },
                    "gpu": { "type": "boolean", "description": "Enable CUDA GPU acceleration if available (default: false)" }
                },
                "required": ["out_dir"]
            }
        },
        {
            "name": "molforge_build_molnova_scene",
            "description": "Generate a Contract 3B molnova.scene.v1 JSON manifest for 600 DPI journal-grade glossy CPK/IGMH 3D rendering in MolNova.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Scene title" },
                    "structure_rel": { "type": "string", "description": "Relative structure file path (default: frame.gro)" },
                    "trajectory_rel": { "type": "string", "description": "Optional relative trajectory path (.xtc/.dmtj)" },
                    "topology_rel": { "type": "string", "description": "Optional relative topology path (system.top)" },
                    "resname_primary": { "type": "string", "description": "Primary residue name (default: OPV)" }
                }
            }
        },
        {
            "name": "molforge_handoff_ecosystem",
            "description": "Prepare a validated cross-repo handoff bundle for WaveCraft, MolNova, or DynaMol (launch=false by default for fail-closed safety).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": { "type": "string", "description": "Target ecosystem tool: molnova, wavecraft, or dynamol" },
                    "out_dir": { "type": "string", "description": "Output directory for handoff files" },
                    "launch": { "type": "boolean", "description": "Whether to launch allowlisted local binary (default: false)" }
                },
                "required": ["target", "out_dir"]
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
        "molforge_eval" => {
            let script = args
                .get("script")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "missing required argument: script".to_string())?;
            let max_ops = args.get("max_operations").and_then(Value::as_u64);
            match crate::eval_vm::eval_mol_script(script, &mut session.mol, max_ops) {
                Ok(out) => Ok(json!({
                    "ok": true,
                    "result": out.value,
                    "logs": out.logs,
                    "operations_cap": out.operations_cap,
                    "active_molecule": {
                        "name": session.mol.name,
                        "formula": mol_formula(&session.mol),
                        "atoms": session.mol.atoms.len(),
                        "bonds": session.mol.bonds.len()
                    }
                })),
                Err(diag) => Err(diag.to_json().to_string()),
            }
        }
        "molforge_doctor" => Ok(crate::doctor_report()),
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
                qc_couplings: args
                    .get("qc_couplings")
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok()),
                external_itp_text: None,
                thin_film_3dc: args
                    .get("thin_film_3dc")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                hpc_scheduler: args
                    .get("hpc_scheduler")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
                energygrps: None,
                freezegrps: None,
                evap_z_nm: None,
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
        "molforge_lint_2d" => {
            let allowlist: Vec<String> = args
                .get("allowlist")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let report = lint_molecule(&session.mol, &allowlist);
            serde_json::to_value(report).map_err(|e| format!("serialization failed: {e}"))
        }
        "molforge_declash_2d" => {
            let max_passes = args
                .get("max_passes")
                .and_then(Value::as_u64)
                .unwrap_or(6)
                .clamp(1, 10) as usize;
            let res = declash_aliphatic_only_2d(&session.mol, max_passes);
            for (aid, p2) in &res.positions {
                if let Some(a) = session.mol.atom_mut(*aid) {
                    a.pos2 = *p2;
                }
            }
            serde_json::to_value(res).map_err(|e| format!("serialization failed: {e}"))
        }
        "molforge_export_cdxml" => {
            let style = args
                .get("style")
                .and_then(Value::as_str)
                .map(StylePreset2D::from_str_loose)
                .unwrap_or(session.mol.style_2d);
            let multipage = args
                .get("multipage")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let xml = write_cdxml(
                &session.mol,
                &CdxmlExportOptions {
                    style,
                    multipage,
                    include_annotations: true,
                },
            );
            Ok(json!({
                "name": session.mol.name,
                "style": style.as_str(),
                "cdxml": xml
            }))
        }
        "molforge_import_cdxml" => {
            let xml = args
                .get("cdxml")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing required argument: cdxml".to_string())?;
            let fallback = args
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("imported_cdxml");
            let mol = parse_cdxml(xml, fallback).map_err(|e| format!("CDXML parse failed: {e}"))?;
            let summary = json!({
                "name": mol.name,
                "formula": mol_formula(&mol),
                "atoms": mol.atoms.len(),
                "bonds": mol.bonds.len(),
                "annotations": mol.annotations.len()
            });
            session.mol = mol;
            Ok(summary)
        }
        "molforge_assemble_polymer_2d" => {
            let ra = args.get("ratio_a").and_then(Value::as_u64).unwrap_or(4) as usize;
            let rb = args.get("ratio_b").and_then(Value::as_u64).unwrap_or(0) as usize;
            let add_bracket = args
                .get("add_bracket")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let plan = plan_copolymer_ratio(ra, rb)
                .map_err(|e| format!("copolymer plan failed: {e}"))?;
            let (poly, cons) = assemble_polymer_2d(&session.mol, None, &plan, add_bracket)
                .map_err(|e| format!("polymer assembly failed: {e}"))?;
            let atoms = poly.atoms.len();
            let bonds = poly.bonds.len();
            let formula = mol_formula(&poly);
            session.mol = poly;
            Ok(json!({
                "formula": formula,
                "atoms": atoms,
                "bonds": bonds,
                "plan": plan,
                "conservation": cons
            }))
        }
        "molforge_run_calchem_couplings" => {
            let out_dir = args
                .get("out_dir")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "missing required argument: out_dir".to_string())?;
            let c_req = CalchemCliRequest {
                xc: args
                    .get("xc")
                    .and_then(Value::as_str)
                    .unwrap_or("b3lyp")
                    .to_string(),
                basis: args
                    .get("basis")
                    .and_then(Value::as_str)
                    .unwrap_or("sto-3g")
                    .to_string(),
                charge: args.get("charge").and_then(Value::as_i64).unwrap_or(0) as i32,
                multiplicity: args
                    .get("multiplicity")
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .max(1) as usize,
                gpu: args.get("gpu").and_then(Value::as_bool).unwrap_or(false),
                write_fchk: true,
                frag_split: None,
            };
            let couplings =
                run_calchem_cli_couplings(&session.mol, &PathBuf::from(out_dir), &c_req)
                    .map_err(|e| format!("CalChem couplings failed: {e}"))?;
            serde_json::to_value(couplings).map_err(|e| format!("serialization failed: {e}"))
        }
        "molforge_build_molnova_scene" => {
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or(&session.mol.name);
            let structure_rel = args
                .get("structure_rel")
                .and_then(Value::as_str)
                .unwrap_or("frame.gro");
            let trajectory_rel = args.get("trajectory_rel").and_then(Value::as_str);
            let topology_rel = args.get("topology_rel").and_then(Value::as_str);
            let resname = args
                .get("resname_primary")
                .and_then(Value::as_str)
                .unwrap_or("OPV");
            Ok(build_molnova_scene_v1(
                title,
                structure_rel,
                trajectory_rel,
                topology_rel,
                resname,
            ))
        }
        "molforge_handoff_ecosystem" => {
            let target = args
                .get("target")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing required argument: target".to_string())?;
            let out_dir = args
                .get("out_dir")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "missing required argument: out_dir".to_string())?;
            let launch = args
                .get("launch")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let res = handoff_to_ecosystem_tool(
                &session.mol,
                target,
                &PathBuf::from(out_dir),
                None,
                launch,
                &EnginePaths::default(),
            )
            .map_err(|e| format!("ecosystem handoff failed: {e}"))?;
            serde_json::to_value(res).map_err(|e| format!("serialization failed: {e}"))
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
        assert_eq!(tools.len(), 18);
    }

    #[test]
    fn mcp_protocol_negotiation_and_structured_content() {
        let mut session = McpSession::new();
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-11-25" }
        });
        let init_resp = handle_jsonrpc_message(&init_req, &mut session).expect("init response");
        assert_eq!(init_resp["result"]["protocolVersion"], "2025-11-25");

        let call_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "molforge_doctor", "arguments": {} }
        });
        let resp = handle_jsonrpc_message(&call_req, &mut session).expect("doctor response");
        assert_eq!(resp["result"]["isError"], false);
        assert_eq!(resp["result"]["structuredContent"]["version"], env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn mcp_dual_framing_content_length_and_newline() {
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let wire = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
        let mut cursor = std::io::Cursor::new(wire.as_bytes());
        let (framing, payload) = read_mcp_frame(&mut cursor, MAX_MCP_MESSAGE_BYTES)
            .expect("io ok")
            .expect("frame");
        assert_eq!(framing, WireFraming::ContentLength);
        assert_eq!(payload.expect("valid payload"), body);

        let mut out = Vec::new();
        write_mcp_frame(&mut out, WireFraming::ContentLength, &json!({"ok": true}))
            .expect("write ok");
        let text = String::from_utf8(out).expect("utf8");
        assert!(text.starts_with("Content-Length: "));
    }

    #[test]
    fn mcp_output_budget_returns_actionable_error() {
        let mut session = McpSession::new();
        session.result_limit_bytes = 64;
        let call_req = json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "tools/call",
            "params": { "name": "molforge_doctor", "arguments": {} }
        });
        let resp = handle_jsonrpc_message(&call_req, &mut session).expect("resp");
        assert_eq!(resp["result"]["isError"], true);
        let text = resp["result"]["content"][0]["text"].as_str().expect("text");
        assert!(text.contains("OUTPUT_TOO_LARGE"));
        assert!(text.contains("how_to_fix"));
    }

    #[test]
    fn mcp_eval_code_mode_executes_and_enforces_fuel() {
        let mut session = McpSession::new();
        let eval_req = json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "molforge_eval",
                "arguments": {
                    "script": "load_preset(\"caffeine\"); let n = atom_count(); print(\"atoms=\" + n); n"
                }
            }
        });
        let resp = handle_jsonrpc_message(&eval_req, &mut session).expect("eval resp");
        assert_eq!(resp["result"]["isError"], false);
        let text = resp["result"]["content"][0]["text"].as_str().expect("text");
        let parsed: Value = serde_json::from_str(text).expect("json");
        assert_eq!(parsed["result"], 24);
        assert_eq!(parsed["active_molecule"]["name"], "Caffeine");

        // Enforce operation fuel limit on infinite loop
        let loop_req = json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {
                "name": "molforge_eval",
                "arguments": {
                    "script": "let i = 0; while true { i += 1; }",
                    "max_operations": 5000
                }
            }
        });
        let loop_resp = handle_jsonrpc_message(&loop_req, &mut session).expect("loop resp");
        assert_eq!(loop_resp["result"]["isError"], true);
        let err_text = loop_resp["result"]["content"][0]["text"].as_str().expect("err");
        assert!(err_text.contains("EVAL_FUEL_EXCEEDED"));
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
