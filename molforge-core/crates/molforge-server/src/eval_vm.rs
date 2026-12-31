//! Pure-Rust deterministic Code Mode sandbox (`molforge_eval`) powered by Rhai.
//!
//! Allows AI agents to compose multi-step molecular discovery, import/export
//! round-trips, chemical validation, topology/planarity/torsion analysis,
//! 2D declashing, and quantum-chemistry input generation in a single MCP call
//! with strict operation fuel, expression depth, and memory caps.

use molforge_core::cdxml::{parse_cdxml, write_cdxml, CdxmlExportOptions};
use molforge_core::chemistry::{
    check_2d_3d_consistency, perceive_aromaticity, perceive_stereocenters, validate_chemistry,
};
use molforge_core::io::{
    infer_bonds_spatial, parse_mol_v2000, parse_pdb, parse_xyz, split_sdf_records, write_gjf,
    write_mol2, write_mol_v2000, write_orca_inp, write_pdb, write_poscar, write_xtb_input,
    write_xyz,
};
use molforge_core::layout2d::declash_aliphatic_only_2d;
use molforge_core::linter::lint_molecule;
use molforge_core::model::Molecule;
use molforge_core::presets::{build_preset, preset_names};
use molforge_core::summary::{
    analyze_geometry_shape, compute_planarity, formula, molecular_weight, resolve_spin_state,
};
use molforge_core::topology::{build_covalent_graph, compute_torsions, perceive_rings};
use rhai::serde::{from_dynamic, to_dynamic};
use rhai::{Dynamic, Engine, EvalAltResult, Scope};
use serde::Serialize;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

pub const DEFAULT_MAX_OPERATIONS: u64 = 500_000;
pub const HARD_MAX_OPERATIONS: u64 = 2_000_000;
pub const MAX_EXPR_DEPTH: usize = 64;
pub const MAX_FUNC_EXPR_DEPTH: usize = 32;
pub const MAX_STRING_SIZE: usize = 1_048_576;
pub const MAX_ARRAY_SIZE: usize = 50_000;
pub const MAX_MAP_SIZE: usize = 10_000;
pub const MAX_LOG_LINES: usize = 200;

/// Structured, deterministic single-source-of-truth entry for one Rhai host
/// function. The frontend "API Catalog", the `--doctor` CLI, the HTTP
/// `/api/ai/doctor` contract and the security test suite all consume this
/// exact catalogue, so a host function can never silently drift out of sync
/// with its documentation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HostFunctionSpec {
    pub name: &'static str,
    pub category: &'static str,
    pub signature: &'static str,
    pub summary: &'static str,
    pub params: &'static [HostParamSpec],
    pub return_type: &'static str,
    pub mutates: bool,
}

/// Structured, deterministic descriptor for one Rhai host-function argument.
/// `param_type` is restricted to `string` / `int` / `float` / `bool`, and
/// `default_value` is a safe raw literal the frontend parameter form pre-fills
/// before generating a legal Rhai call expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HostParamSpec {
    pub name: &'static str,
    pub param_type: &'static str,
    pub default_value: &'static str,
}

/// The complete, ordered catalogue of the 36 registered Rhai host functions.
///
/// Categories: `inspect` (read-only queries), `build` (load/replace molecule),
/// `edit` (mutate in place), `geometry` (spatial analysis), `export`
/// (format serialization) and `qc` (quantum-chemistry input generation).
pub const HOST_API_CATALOG: &[HostFunctionSpec] = &[
    HostFunctionSpec { name: "atom_count", category: "inspect", signature: "atom_count() -> int", summary: "Total number of atoms in the active molecule.", params: &[], return_type: "int", mutates: false },
    HostFunctionSpec { name: "bond_count", category: "inspect", signature: "bond_count() -> int", summary: "Total number of bonds in the active molecule.", params: &[], return_type: "int", mutates: false },
    HostFunctionSpec { name: "mol_name", category: "inspect", signature: "mol_name() -> string", summary: "Current molecule display name.", params: &[], return_type: "string", mutates: false },
    HostFunctionSpec { name: "mol_info", category: "inspect", signature: "mol_info() -> map", summary: "Name, formula, weight, atom/bond counts and element list.", params: &[], return_type: "map", mutates: false },
    HostFunctionSpec { name: "list_presets", category: "inspect", signature: "list_presets() -> array", summary: "List available built-in molecular preset IDs.", params: &[], return_type: "array", mutates: false },
    HostFunctionSpec { name: "load_preset", category: "build", signature: "load_preset(id: string) -> map", summary: "Replace the active molecule with a built-in preset and return its summary.", params: &[HostParamSpec { name: "id", param_type: "string", default_value: "caffeine" }], return_type: "map", mutates: true },
    HostFunctionSpec { name: "formula", category: "inspect", signature: "formula() -> string", summary: "Molecular formula (Hill-like ordering).", params: &[], return_type: "string", mutates: false },
    HostFunctionSpec { name: "molecular_weight", category: "inspect", signature: "molecular_weight() -> float", summary: "Molecular weight in g/mol.", params: &[], return_type: "float", mutates: false },
    HostFunctionSpec { name: "geometry_shape", category: "geometry", signature: "geometry_shape() -> string", summary: "Coarse 3D geometry shape classification.", params: &[], return_type: "string", mutates: false },
    HostFunctionSpec { name: "planarity", category: "geometry", signature: "planarity() -> map", summary: "Planarity metrics (MPP / RMSD from best-fit plane).", params: &[], return_type: "map", mutates: false },
    HostFunctionSpec { name: "spin_state", category: "inspect", signature: "spin_state() -> map", summary: "Charge, multiplicity and spin label.", params: &[], return_type: "map", mutates: false },
    HostFunctionSpec { name: "lint", category: "inspect", signature: "lint() -> map", summary: "Chemistry/style lint report.", params: &[], return_type: "map", mutates: false },
    HostFunctionSpec { name: "validate_chemistry", category: "inspect", signature: "validate_chemistry() -> map", summary: "Chemical validity report (valences etc.).", params: &[], return_type: "map", mutates: false },
    HostFunctionSpec { name: "perceive_aromaticity", category: "edit", signature: "perceive_aromaticity() -> map", summary: "Perceive aromatic rings and update the active molecule.", params: &[], return_type: "map", mutates: true },
    HostFunctionSpec { name: "stereocenters", category: "inspect", signature: "stereocenters() -> array", summary: "List detected stereocenters.", params: &[], return_type: "array", mutates: false },
    HostFunctionSpec { name: "check_2d_3d_sync", category: "inspect", signature: "check_2d_3d_sync() -> map", summary: "2D/3D geometry consistency report.", params: &[], return_type: "map", mutates: false },
    HostFunctionSpec { name: "infer_bonds", category: "edit", signature: "infer_bonds() -> int", summary: "Infer bonds from 3D coordinates; returns the new bond count.", params: &[], return_type: "int", mutates: true },
    HostFunctionSpec { name: "ring_count", category: "inspect", signature: "ring_count() -> int", summary: "Number of rings (SSSR) in the molecule.", params: &[], return_type: "int", mutates: false },
    HostFunctionSpec { name: "torsions", category: "geometry", signature: "torsions() -> map", summary: "Torsion angles report.", params: &[], return_type: "map", mutates: false },
    HostFunctionSpec { name: "declash_2d", category: "edit", signature: "declash_2d(max_passes: int) -> map", summary: "Run 2D declash layout and return the layout report.", params: &[HostParamSpec { name: "max_passes", param_type: "int", default_value: "3" }], return_type: "map", mutates: true },
    HostFunctionSpec { name: "import_xyz", category: "build", signature: "import_xyz(text: string, name: string) -> map", summary: "Import a molecule from XYZ text.", params: &[HostParamSpec { name: "text", param_type: "string", default_value: "" }, HostParamSpec { name: "name", param_type: "string", default_value: "Imported" }], return_type: "map", mutates: true },
    HostFunctionSpec { name: "import_mol", category: "build", signature: "import_mol(text: string, name: string) -> map", summary: "Import a molecule from V2000 MOL/SDF text.", params: &[HostParamSpec { name: "text", param_type: "string", default_value: "" }, HostParamSpec { name: "name", param_type: "string", default_value: "Imported" }], return_type: "map", mutates: true },
    HostFunctionSpec { name: "import_pdb", category: "build", signature: "import_pdb(text: string, name: string) -> map", summary: "Import a molecule from PDB text.", params: &[HostParamSpec { name: "text", param_type: "string", default_value: "" }, HostParamSpec { name: "name", param_type: "string", default_value: "Imported" }], return_type: "map", mutates: true },
    HostFunctionSpec { name: "import_cdxml", category: "build", signature: "import_cdxml(xml: string, name: string) -> map", summary: "Import a molecule from CDXML text.", params: &[HostParamSpec { name: "xml", param_type: "string", default_value: "" }, HostParamSpec { name: "name", param_type: "string", default_value: "Imported" }], return_type: "map", mutates: true },
    HostFunctionSpec { name: "export_xyz", category: "export", signature: "export_xyz() -> string", summary: "Serialize the molecule as XYZ text.", params: &[], return_type: "string", mutates: false },
    HostFunctionSpec { name: "export_mol", category: "export", signature: "export_mol() -> string", summary: "Serialize the molecule as V2000 MOL text.", params: &[], return_type: "string", mutates: false },
    HostFunctionSpec { name: "export_pdb", category: "export", signature: "export_pdb() -> string", summary: "Serialize the molecule as PDB text.", params: &[], return_type: "string", mutates: false },
    HostFunctionSpec { name: "export_mol2", category: "export", signature: "export_mol2() -> string", summary: "Serialize the molecule as MOL2 text.", params: &[], return_type: "string", mutates: false },
    HostFunctionSpec { name: "export_poscar", category: "export", signature: "export_poscar() -> string", summary: "Serialize the molecule as POSCAR/VASP text.", params: &[], return_type: "string", mutates: false },
    HostFunctionSpec { name: "export_cdxml", category: "export", signature: "export_cdxml() -> string", summary: "Serialize the molecule as CDXML text.", params: &[], return_type: "string", mutates: false },
    HostFunctionSpec { name: "export_gjf", category: "qc", signature: "export_gjf(method: string, basis: string, charge: int, mult: int, optimize: bool) -> string", summary: "Generate a Gaussian input file (.gjf).", params: &[HostParamSpec { name: "method", param_type: "string", default_value: "B3LYP" }, HostParamSpec { name: "basis", param_type: "string", default_value: "6-31G(d)" }, HostParamSpec { name: "charge", param_type: "int", default_value: "0" }, HostParamSpec { name: "mult", param_type: "int", default_value: "1" }, HostParamSpec { name: "optimize", param_type: "bool", default_value: "true" }], return_type: "string", mutates: false },
    HostFunctionSpec { name: "export_orca", category: "qc", signature: "export_orca(method: string, basis: string, charge: int, mult: int, optimize: bool) -> string", summary: "Generate an ORCA input file.", params: &[HostParamSpec { name: "method", param_type: "string", default_value: "B3LYP" }, HostParamSpec { name: "basis", param_type: "string", default_value: "def2-SVP" }, HostParamSpec { name: "charge", param_type: "int", default_value: "0" }, HostParamSpec { name: "mult", param_type: "int", default_value: "1" }, HostParamSpec { name: "optimize", param_type: "bool", default_value: "true" }], return_type: "string", mutates: false },
    HostFunctionSpec { name: "export_xtb", category: "qc", signature: "export_xtb(method: string, charge: int, mult: int) -> string", summary: "Generate an xTB input file.", params: &[HostParamSpec { name: "method", param_type: "string", default_value: "GFN2-xTB" }, HostParamSpec { name: "charge", param_type: "int", default_value: "0" }, HostParamSpec { name: "mult", param_type: "int", default_value: "1" }], return_type: "string", mutates: false },
    HostFunctionSpec { name: "screen_sdf", category: "inspect", signature: "screen_sdf(text: string, max_records: int) -> map", summary: "Split and screen a multi-record SDF payload ($$$$-delimited) without mutating the active molecule.", params: &[HostParamSpec { name: "text", param_type: "string", default_value: "" }, HostParamSpec { name: "max_records", param_type: "int", default_value: "100" }], return_type: "map", mutates: false },
    HostFunctionSpec { name: "load_sdf_record", category: "build", signature: "load_sdf_record(text: string, index: int) -> bool", summary: "Load a 1-based record from a multi-record SDF payload ($$$$-delimited) into the active molecule.", params: &[HostParamSpec { name: "text", param_type: "string", default_value: "" }, HostParamSpec { name: "index", param_type: "int", default_value: "1" }], return_type: "bool", mutates: true },
    HostFunctionSpec { name: "export_sdf_subset", category: "export", signature: "export_sdf_subset(text: string, indices_csv: string) -> string", summary: "Extract an ordered, deduplicated multi-record SDF subset by 1-based indices CSV without mutating the active molecule.", params: &[HostParamSpec { name: "text", param_type: "string", default_value: "" }, HostParamSpec { name: "indices_csv", param_type: "string", default_value: "1" }], return_type: "string", mutates: false },
];

/// Returns the full structured host-function catalogue (single source of truth).
pub fn host_api_catalog() -> Vec<HostFunctionSpec> {
    HOST_API_CATALOG.to_vec()
}

/// Returns the registered host-function names in catalogue order.
pub fn host_function_names() -> Vec<&'static str> {
    HOST_API_CATALOG.iter().map(|spec| spec.name).collect()
}

#[derive(Debug)]
pub struct EvalOutcome {
    pub value: Value,
    pub logs: Vec<String>,
    pub operations_cap: u64,
}

#[derive(Debug)]
pub struct EvalDiagnostic {
    pub code: &'static str,
    pub message: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub how_to_fix: String,
    pub logs: Vec<String>,
}

impl EvalDiagnostic {
    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code,
            "message": self.message,
            "line": self.line,
            "column": self.column,
            "how_to_fix": self.how_to_fix,
            "logs": self.logs
        })
    }
}

fn json_to_dynamic(val: &Value) -> Dynamic {
    to_dynamic(val).unwrap_or(Dynamic::UNIT)
}

fn dynamic_to_json(val: Dynamic) -> Value {
    from_dynamic::<Value>(&val).unwrap_or_else(|_| Value::String(val.to_string()))
}

fn runtime_err(msg: impl Into<String>) -> Box<EvalAltResult> {
    Box::new(EvalAltResult::ErrorRuntime(
        Dynamic::from(msg.into()),
        rhai::Position::NONE,
    ))
}

fn mol_summary_json(m: &Molecule) -> Value {
    json!({
        "name": m.name,
        "formula": formula(m),
        "molecular_weight": molecular_weight(m),
        "atom_count": m.atoms.len(),
        "bond_count": m.bonds.len()
    })
}

pub fn eval_mol_script(
    script: &str,
    mol: &mut Molecule,
    max_ops: Option<u64>,
) -> Result<EvalOutcome, EvalDiagnostic> {
    let ops_cap = max_ops
        .unwrap_or(DEFAULT_MAX_OPERATIONS)
        .clamp(1_000, HARD_MAX_OPERATIONS);

    let shared_mol = Rc::new(RefCell::new(mol.clone()));
    let logs = Rc::new(RefCell::new(Vec::<String>::new()));

    let mut engine = Engine::new();
    engine.set_max_operations(ops_cap);
    engine.set_max_expr_depths(MAX_EXPR_DEPTH, MAX_FUNC_EXPR_DEPTH);
    engine.set_max_string_size(MAX_STRING_SIZE);
    engine.set_max_array_size(MAX_ARRAY_SIZE);
    engine.set_max_map_size(MAX_MAP_SIZE);

    {
        let logs_ref = Rc::clone(&logs);
        engine.on_print(move |msg| {
            let mut guard = logs_ref.borrow_mut();
            if guard.len() < MAX_LOG_LINES {
                guard.push(msg.to_string());
            }
        });
    }

    // --- Inspection & Discovery ---
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("atom_count", move || -> i64 {
            m.borrow().atoms.len() as i64
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("bond_count", move || -> i64 {
            m.borrow().bonds.len() as i64
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("mol_name", move || -> String { m.borrow().name.clone() });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("mol_info", move || -> Dynamic {
            let cur = m.borrow();
            let elements: Vec<String> = cur
                .atoms
                .iter()
                .map(|a| molforge_core::elements::symbol_of(a.z).to_string())
                .collect();
            json_to_dynamic(&json!({
                "name": cur.name,
                "formula": formula(&cur),
                "molecular_weight": molecular_weight(&cur),
                "atom_count": cur.atoms.len(),
                "bond_count": cur.bonds.len(),
                "elements": elements
            }))
        });
    }
    engine.register_fn("list_presets", || -> Dynamic {
        json_to_dynamic(&json!(preset_names()))
    });
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn(
            "load_preset",
            move |id: &str| -> Result<Dynamic, Box<EvalAltResult>> {
                let loaded = build_preset(id).ok_or_else(|| {
                    runtime_err(format!(
                        "unknown preset '{id}'; call list_presets() to inspect available presets"
                    ))
                })?;
                let summary = mol_summary_json(&loaded);
                *m.borrow_mut() = loaded;
                Ok(json_to_dynamic(&summary))
            },
        );
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("formula", move || -> String { formula(&m.borrow()) });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("molecular_weight", move || -> f64 {
            molecular_weight(&m.borrow())
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("geometry_shape", move || -> String {
            analyze_geometry_shape(&m.borrow())
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("planarity", move || -> Result<Dynamic, Box<EvalAltResult>> {
            let res = compute_planarity(&m.borrow()).map_err(|e| runtime_err(e.to_string()))?;
            let val = serde_json::to_value(res).unwrap_or_else(|_| json!({}));
            Ok(json_to_dynamic(&val))
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("spin_state", move || -> Dynamic {
            let (charge, multiplicity, label) = resolve_spin_state(&m.borrow());
            json_to_dynamic(&json!({
                "charge": charge,
                "multiplicity": multiplicity,
                "label": label
            }))
        });
    }

    // --- Chemistry, Topology & 2D Layout ---
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("lint", move || -> Dynamic {
            let cur = m.borrow();
            let report = lint_molecule(&cur, &[]);
            let val = serde_json::to_value(report).unwrap_or_else(|_| json!({}));
            json_to_dynamic(&val)
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("validate_chemistry", move || -> Dynamic {
            let report = validate_chemistry(&m.borrow());
            let val = serde_json::to_value(report).unwrap_or_else(|_| json!({}));
            json_to_dynamic(&val)
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("perceive_aromaticity", move || -> Dynamic {
            let mut cur = m.borrow_mut();
            let res = perceive_aromaticity(&mut cur);
            let val = serde_json::to_value(res).unwrap_or_else(|_| json!({}));
            json_to_dynamic(&val)
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("stereocenters", move || -> Dynamic {
            let centers = perceive_stereocenters(&m.borrow());
            let val = serde_json::to_value(centers).unwrap_or_else(|_| json!([]));
            json_to_dynamic(&val)
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("check_2d_3d_sync", move || -> Dynamic {
            let report = check_2d_3d_consistency(&m.borrow());
            let val = serde_json::to_value(report).unwrap_or_else(|_| json!({}));
            json_to_dynamic(&val)
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("infer_bonds", move || -> i64 {
            let mut cur = m.borrow_mut();
            infer_bonds_spatial(&mut cur);
            cur.bonds.len() as i64
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("ring_count", move || -> i64 {
            let cur = m.borrow();
            let (adj, edges) = build_covalent_graph(&cur);
            perceive_rings(&adj, &edges).len() as i64
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("torsions", move || -> Result<Dynamic, Box<EvalAltResult>> {
            let res = compute_torsions(&m.borrow()).map_err(|e| runtime_err(e.to_string()))?;
            let val = serde_json::to_value(res).unwrap_or_else(|_| json!({}));
            Ok(json_to_dynamic(&val))
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("declash_2d", move |max_passes: i64| -> Dynamic {
            let passes = max_passes.clamp(1, 10) as usize;
            let mut cur = m.borrow_mut();
            let res = declash_aliphatic_only_2d(&cur, passes);
            for (aid, p2) in &res.positions {
                if let Some(a) = cur.atom_mut(*aid) {
                    a.pos2 = *p2;
                }
            }
            let val = serde_json::to_value(res).unwrap_or_else(|_| json!({}));
            json_to_dynamic(&val)
        });
    }

    // --- Multi-format Import ---
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn(
            "import_xyz",
            move |text: &str, name: &str| -> Result<Dynamic, Box<EvalAltResult>> {
                let loaded = parse_xyz(text, name).map_err(|e| runtime_err(e.to_string()))?;
                let summary = mol_summary_json(&loaded);
                *m.borrow_mut() = loaded;
                Ok(json_to_dynamic(&summary))
            },
        );
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn(
            "import_mol",
            move |text: &str, name: &str| -> Result<Dynamic, Box<EvalAltResult>> {
                let loaded = parse_mol_v2000(text, name).map_err(|e| runtime_err(e.to_string()))?;
                let summary = mol_summary_json(&loaded);
                *m.borrow_mut() = loaded;
                Ok(json_to_dynamic(&summary))
            },
        );
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("load_sdf_record", move |text: &str, index: i64| -> bool {
            if index < 1 {
                return false;
            }
            let Some(zero_idx) = usize::try_from(index - 1).ok() else {
                return false;
            };
            let records = split_sdf_records(text);
            let Some(record) = records.get(zero_idx) else {
                return false;
            };
            let Ok(parsed) = parse_mol_v2000(record, &format!("sdf_record_{index}")) else {
                return false;
            };
            *m.borrow_mut() = parsed;
            true
        });
    }
    engine.register_fn(
        "export_sdf_subset",
        move |text: &str, indices_csv: &str| -> String {
            const MAX_SUBSET_RECORDS: usize = 500;
            let records = split_sdf_records(text);
            if records.is_empty() {
                return String::new();
            }
            let mut seen = std::collections::HashSet::new();
            let mut out = String::new();
            let mut count = 0usize;
            for token in indices_csv.split(|c: char| c == ',' || c.is_ascii_whitespace()) {
                let trimmed = token.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(one_based) = trimmed.parse::<usize>() else {
                    continue;
                };
                if one_based == 0 || !seen.insert(one_based) {
                    continue;
                }
                if let Some(rec) = records.get(one_based - 1) {
                    out.push_str(rec.trim_end_matches(['\r', '\n']));
                    out.push_str("\n$$$$\n");
                    count += 1;
                    if count >= MAX_SUBSET_RECORDS {
                        break;
                    }
                }
            }
            out
        },
    );
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn(
            "import_pdb",
            move |text: &str, name: &str| -> Result<Dynamic, Box<EvalAltResult>> {
                let loaded = parse_pdb(text, name).map_err(|e| runtime_err(e.to_string()))?;
                let summary = mol_summary_json(&loaded);
                *m.borrow_mut() = loaded;
                Ok(json_to_dynamic(&summary))
            },
        );
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn(
            "import_cdxml",
            move |xml: &str, name: &str| -> Result<Dynamic, Box<EvalAltResult>> {
                let loaded = parse_cdxml(xml, name).map_err(|e| runtime_err(e.to_string()))?;
                let summary = mol_summary_json(&loaded);
                *m.borrow_mut() = loaded;
                Ok(json_to_dynamic(&summary))
            },
        );
    }

    // --- Multi-format & Quantum Chemistry Export ---
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("export_xyz", move || -> String { write_xyz(&m.borrow()) });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("export_mol", move || -> String {
            write_mol_v2000(&m.borrow())
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("export_pdb", move || -> String { write_pdb(&m.borrow()) });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("export_mol2", move || -> String { write_mol2(&m.borrow()) });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("export_poscar", move || -> String {
            write_poscar(&m.borrow())
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("export_cdxml", move || -> String {
            let cur = m.borrow();
            write_cdxml(
                &cur,
                &CdxmlExportOptions {
                    style: cur.style_2d,
                    multipage: true,
                    include_annotations: true,
                },
            )
        });
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn(
            "export_gjf",
            move |method: &str, basis: &str, charge: i64, mult: i64, optimize: bool| -> String {
                let c = charge.clamp(-32, 32) as i32;
                let mu = mult.clamp(1, 16) as u32;
                write_gjf(&m.borrow(), method, basis, c, mu, optimize)
            },
        );
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn(
            "export_orca",
            move |method: &str, basis: &str, charge: i64, mult: i64, optimize: bool| -> String {
                let c = charge.clamp(-32, 32) as i32;
                let mu = mult.clamp(1, 16) as u32;
                write_orca_inp(&m.borrow(), method, basis, c, mu, optimize)
            },
        );
    }
    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn(
            "export_xtb",
            move |method: &str, charge: i64, mult: i64| -> String {
                let c = charge.clamp(-32, 32) as i32;
                let mu = mult.clamp(1, 16) as u32;
                write_xtb_input(&m.borrow(), method, c, mu)
            },
        );
    }

    // --- Batch Multi-Record Screening (read-only) ---
    {
        engine.register_fn("screen_sdf", move |text: &str, max_records: i64| -> Dynamic {
            let cap = max_records.clamp(1, 500) as usize;
            let records = split_sdf_records(text);
            let total_in_payload = records.len();
            let truncated = total_in_payload > cap;
            let mut passed: usize = 0;
            let mut failed: usize = 0;
            let mut rows: Vec<Value> = Vec::with_capacity(total_in_payload.min(cap));

            for (idx, rec) in records.iter().take(cap).enumerate() {
                let record_num = idx + 1;
                let default_name = format!("record_{record_num}");
                match parse_mol_v2000(rec, &default_name) {
                    Ok(mol) => {
                        passed += 1;
                        let (adj, edges) = build_covalent_graph(&mol);
                        let rings = perceive_rings(&adj, &edges).len();
                        let val = validate_chemistry(&mol);
                        rows.push(json!({
                            "index": record_num,
                            "ok": true,
                            "name": mol.name,
                            "formula": formula(&mol),
                            "molecular_weight": (molecular_weight(&mol) * 1000.0).round() / 1000.0,
                            "atom_count": mol.atoms.len(),
                            "bond_count": mol.bonds.len(),
                            "ring_count": rings,
                            "chemistry_valid": val.valid,
                        }));
                    }
                    Err(e) => {
                        failed += 1;
                        rows.push(json!({
                            "index": record_num,
                            "ok": false,
                            "error": e.to_string(),
                        }));
                    }
                }
            }

            let summary = json!({
                "total_in_payload": total_in_payload,
                "processed": rows.len(),
                "passed": passed,
                "failed": failed,
                "truncated": truncated,
                "rows": rows,
            });
            json_to_dynamic(&summary)
        });
    }

    let mut scope = Scope::new();
    match engine.eval_with_scope::<Dynamic>(&mut scope, script) {
        Ok(result) => {
            *mol = shared_mol.borrow().clone();
            let captured_logs = logs.borrow().clone();
            Ok(EvalOutcome {
                value: dynamic_to_json(result),
                logs: captured_logs,
                operations_cap: ops_cap,
            })
        }
        Err(err) => {
            let pos = err.position();
            let line = pos.line();
            let column = pos.position();
            let (code, how_to_fix) = match *err {
                EvalAltResult::ErrorTooManyOperations(_) => (
                    "EVAL_FUEL_EXCEEDED",
                    format!(
                        "Script exceeded the {ops_cap}-operation sandbox limit. Reduce loop iterations or pass a higher max_operations (up to {HARD_MAX_OPERATIONS})."
                    ),
                ),
                EvalAltResult::ErrorParsing(_, _) => (
                    "EVAL_SYNTAX_ERROR",
                    "Fix the Rhai script syntax at the reported line/column. Remember semicolons between statements and `let x = ...;` for bindings.".to_string(),
                ),
                EvalAltResult::ErrorFunctionNotFound(_, _) => (
                    "EVAL_UNKNOWN_HOST_FN",
                    format!(
                        "Use only documented host functions (see molforge_doctor -> code_mode_catalog): {}.",
                        host_function_names().join(", ")
                    ),
                ),
                _ => (
                    "EVAL_RUNTIME_ERROR",
                    "Check arguments and types passed to host functions; inspect the reported line/column and error message.".to_string(),
                ),
            };
            Err(EvalDiagnostic {
                code,
                message: err.to_string(),
                line,
                column,
                how_to_fix,
                logs: logs.borrow().clone(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eval_batch_preset_screening_and_qc_export() {
        let mut mol = Molecule::new("empty");
        let script = r#"
            let presets = list_presets();
            let screened = [];
            for id in ["benzene", "caffeine"] {
                let s = load_preset(id);
                let rings = ring_count();
                let gjf = export_gjf("B3LYP", "6-31G(d)", 0, 1, true);
                screened.push(#{
                    id: id,
                    formula: formula(),
                    mw: molecular_weight(),
                    rings: rings,
                    has_gjf: gjf.contains("B3LYP")
                });
            }
            #{ preset_total: presets.len(), screened: screened }
        "#;
        let out = eval_mol_script(script, &mut mol, None).expect("script must succeed");
        assert!(out.value["preset_total"].as_i64().unwrap_or(0) >= 6);
        let screened = out.value["screened"].as_array().expect("screened array");
        assert_eq!(screened.len(), 2);
        assert_eq!(screened[0]["id"], "benzene");
        assert_eq!(screened[0]["rings"], 1);
        assert_eq!(screened[0]["has_gjf"], true);
        assert_eq!(screened[1]["id"], "caffeine");
        assert_eq!(screened[1]["rings"], 2);
    }

    #[test]
    fn eval_multiformat_roundtrip_preserves_atom_count() {
        let mut mol = build_preset("benzene").expect("benzene preset");
        let script = r#"
            let n0 = atom_count();
            let mol_txt = export_mol();
            import_mol(mol_txt, "benzene_rt_mol");
            let n_mol = atom_count();
            let xyz_txt = export_xyz();
            import_xyz(xyz_txt, "benzene_rt_xyz");
            let n_xyz = atom_count();
            let b_inferred = infer_bonds();
            let cdxml_txt = export_cdxml();
            import_cdxml(cdxml_txt, "benzene_rt_cdxml");
            let n_cdxml = atom_count();
            #{ n0: n0, n_mol: n_mol, n_xyz: n_xyz, b_inferred: b_inferred, n_cdxml: n_cdxml }
        "#;
        let out = eval_mol_script(script, &mut mol, None).expect("roundtrip script must succeed");
        assert_eq!(out.value["n0"], 12);
        assert_eq!(out.value["n_mol"], 12);
        assert_eq!(out.value["n_xyz"], 12);
        assert!(out.value["b_inferred"].as_i64().unwrap_or(0) >= 12);
        assert_eq!(out.value["n_cdxml"], 12);
    }

    #[test]
    fn eval_chemistry_and_planarity_queries() {
        let mut mol = build_preset("benzene").expect("benzene preset");
        let script = r#"
            let p = planarity();
            let v = validate_chemistry();
            let s = spin_state();
            let a = perceive_aromaticity();
            #{
                shape: geometry_shape(),
                spin_mult: s.multiplicity,
                has_planarity: p != (),
                has_validation: v != (),
                has_aromaticity: a != ()
            }
        "#;
        let out = eval_mol_script(script, &mut mol, None).expect("chemistry script must succeed");
        assert_eq!(out.value["spin_mult"], 1);
        assert_eq!(out.value["has_planarity"], true);
        assert_eq!(out.value["has_validation"], true);
        assert_eq!(out.value["has_aromaticity"], true);
    }

    #[test]
    fn host_catalog_is_complete_unique_and_well_formed() {
        let catalog = host_api_catalog();
        assert_eq!(catalog.len(), 36, "expected exactly 36 host functions");

        let allowed: &[&str] = &["inspect", "build", "edit", "geometry", "export", "qc"];
        let mut names = std::collections::HashSet::new();
        for spec in &catalog {
            assert!(!spec.name.is_empty(), "name must be non-empty");
            assert!(
                names.insert(spec.name),
                "duplicate host function name: {}",
                spec.name
            );
            assert!(
                allowed.contains(&spec.category),
                "unexpected category '{}' for {}",
                spec.category,
                spec.name
            );
            assert!(!spec.signature.is_empty(), "signature must be non-empty for {}", spec.name);
            assert!(!spec.summary.is_empty(), "summary must be non-empty for {}", spec.name);
            assert!(
                spec.signature.starts_with(spec.name),
                "signature '{}' must start with its function name",
                spec.signature
            );
        }

        // Mutating functions must be flagged, read-only functions must not.
        let mutating: &[&str] = &[
            "load_preset",
            "perceive_aromaticity",
            "infer_bonds",
            "declash_2d",
            "import_xyz",
            "import_mol",
            "import_pdb",
            "import_cdxml",
            "load_sdf_record",
        ];
        for spec in &catalog {
            let expected = mutating.contains(&spec.name);
            assert_eq!(
                spec.mutates, expected,
                "mutates flag mismatch for {}",
                spec.name
            );
        }
    }

    #[test]
    fn load_sdf_record_loads_valid_record_and_rejects_bad_or_oob_without_mutating() {
        let mut active = build_preset("benzene").expect("benzene preset");
        let script = r#"
            let benzene = export_mol();
            load_preset("water");
            let water = export_mol();
            load_preset("caffeine");
            let payload = benzene + "\n$$$$\n" + water + "\n$$$$\n";
            let loaded = load_sdf_record(payload, 2);
            let loaded_formula = formula();
            let bad = load_sdf_record("not a molfile", 1);
            let after_bad_formula = formula();
            let oob = load_sdf_record(payload, 3);
            let after_oob_formula = formula();
            let zero = load_sdf_record(payload, 0);
            #{ loaded: loaded, loaded_formula: loaded_formula, bad: bad,
               after_bad_formula: after_bad_formula, oob: oob,
               after_oob_formula: after_oob_formula, zero: zero }
        "#;
        let out = eval_mol_script(script, &mut active, None).expect("load script");
        assert_eq!(out.value["loaded"], true);
        assert_eq!(out.value["loaded_formula"], "H2O");
        assert_eq!(out.value["bad"], false);
        assert_eq!(out.value["after_bad_formula"], "H2O");
        assert_eq!(out.value["oob"], false);
        assert_eq!(out.value["after_oob_formula"], "H2O");
        assert_eq!(out.value["zero"], false);
        assert_eq!(active.name, "sdf_record_2");
    }

    #[test]
    fn export_sdf_subset_preserves_order_deduplicates_and_ignores_invalid_indices() {
        let mut active = build_preset("caffeine").expect("caffeine preset");
        let before_atoms = active.atoms.len();
        let before_name = active.name.clone();
        let script = r#"
            load_preset("benzene");
            let benzene = export_mol();
            load_preset("water");
            let water = export_mol();
            load_preset("caffeine");
            let payload = benzene + "\n$$$$\n" + water + "\n$$$$\n";
            let subset = export_sdf_subset(payload, "2, 0, bad, 99, 1, 2");
            let empty_subset = export_sdf_subset(payload, "0, -1, nope, 99");
            let rescreened = screen_sdf(subset, 10);
            #{ subset: subset, empty_subset: empty_subset, rescreened: rescreened }
        "#;
        let out = eval_mol_script(script, &mut active, None).expect("subset script");
        assert_eq!(out.value["empty_subset"], "");
        let rows = out.value["rescreened"]["rows"]
            .as_array()
            .expect("rescreened rows");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["formula"], "H2O");
        assert_eq!(rows[1]["formula"], "C6H6");
        assert_eq!(active.atoms.len(), before_atoms);
        assert_eq!(active.name, before_name);
    }

    #[test]
    fn screen_sdf_screens_multi_record_payload_without_mutating_active_molecule() {
        let mut active = build_preset("caffeine").expect("caffeine preset");
        let orig_name = active.name.clone();
        let orig_atoms = active.atoms.len();

        let script = r#"
            let orig_formula = formula();
            let b = load_preset("benzene");
            let b_mol = export_mol();
            let w = load_preset("water");
            let w_mol = export_mol();
            // Restore caffeine as active before screening
            load_preset("caffeine");
            let payload = b_mol + "\n$$$$\nCORRUPT RECORD\n$$$$\n" + w_mol + "\n$$$$\n";
            let full = screen_sdf(payload, 10);
            let capped = screen_sdf(payload, 2);
            let min_clamped = screen_sdf(payload, 0);
            #{
                orig_formula: orig_formula,
                after_formula: formula(),
                full: full,
                capped: capped,
                min_clamped: min_clamped
            }
        "#;

        let out = eval_mol_script(script, &mut active, None).expect("screen_sdf script");
        assert_eq!(active.name, orig_name);
        assert_eq!(active.atoms.len(), orig_atoms);
        assert_eq!(out.value["orig_formula"], out.value["after_formula"]);

        let full = &out.value["full"];
        assert_eq!(full["total_in_payload"], 3);
        assert_eq!(full["processed"], 3);
        assert_eq!(full["passed"], 2);
        assert_eq!(full["failed"], 1);
        assert_eq!(full["truncated"], false);
        let rows = full["rows"].as_array().expect("rows array");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["ok"], true);
        assert_eq!(rows[0]["formula"], "C6H6");
        assert_eq!(rows[0]["ring_count"], 1);
        assert_eq!(rows[1]["ok"], false);
        assert!(rows[1]["error"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(rows[2]["ok"], true);
        assert_eq!(rows[2]["formula"], "H2O");

        let capped = &out.value["capped"];
        assert_eq!(capped["total_in_payload"], 3);
        assert_eq!(capped["processed"], 2);
        assert_eq!(capped["truncated"], true);

        let min_clamped = &out.value["min_clamped"];
        assert_eq!(min_clamped["processed"], 1);
        assert_eq!(min_clamped["truncated"], true);
    }

    #[test]
    fn builtin_multi_sdf_recipe_runs_read_only_in_rhai_engine() {
        let mut active = build_preset("benzene").expect("benzene preset");
        let orig_atoms = active.atoms.len();
        let script = r#"
let active_mol = export_mol();
let water = "Water\n  MolForge\n\n  3  2  0  0  0  0  0  0  0  0999 V2000\n    0.0000    0.0000    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0\n    0.7570    0.5860    0.0000 H   0  0  0  0  0  0  0  0  0  0  0  0\n   -0.7570    0.5860    0.0000 H   0  0  0  0  0  0  0  0  0  0  0  0\n  1  2  1  0  0  0  0\n  1  3  1  0  0  0  0\nM  END";
let payload = active_mol + "\n$$$$\n" + water + "\n$$$$\n";
screen_sdf(payload, 50)
"#;
        let out = eval_mol_script(script, &mut active, None).expect("recipe must run cleanly");
        assert_eq!(active.atoms.len(), orig_atoms);
        assert_eq!(out.value["total_in_payload"], 2);
        assert_eq!(out.value["passed"], 2);
        assert_eq!(out.value["failed"], 0);
        assert_eq!(out.value["rows"][0]["formula"], "C6H6");
        assert_eq!(out.value["rows"][1]["formula"], "H2O");
    }
}
