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
    infer_bonds_spatial, parse_mol_v2000, parse_pdb, parse_xyz, write_gjf, write_mol2,
    write_mol_v2000, write_orca_inp, write_pdb, write_poscar, write_xtb_input, write_xyz,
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

pub const HOST_FUNCTIONS: &[&str] = &[
    "atom_count",
    "bond_count",
    "mol_name",
    "mol_info",
    "list_presets",
    "load_preset",
    "formula",
    "molecular_weight",
    "geometry_shape",
    "planarity",
    "spin_state",
    "lint",
    "validate_chemistry",
    "perceive_aromaticity",
    "stereocenters",
    "check_2d_3d_sync",
    "infer_bonds",
    "ring_count",
    "torsions",
    "declash_2d",
    "import_xyz",
    "import_mol",
    "import_pdb",
    "import_cdxml",
    "export_xyz",
    "export_mol",
    "export_pdb",
    "export_mol2",
    "export_poscar",
    "export_cdxml",
    "export_gjf",
    "export_orca",
    "export_xtb",
];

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
                        "Use only documented host functions (see molforge_doctor -> mcp.code_mode.host_functions): {}.",
                        HOST_FUNCTIONS.join(", ")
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
}
