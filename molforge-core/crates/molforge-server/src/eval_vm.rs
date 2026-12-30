//! Pure-Rust deterministic Code Mode sandbox (`molforge_eval`) powered by Rhai.
//!
//! Allows AI agents to compose multi-step molecular inspection, preset loading,
//! chemical linting, 2D declashing, and XYZ/CDXML export in a single MCP tool call
//! with strict operation fuel, expression depth, and memory caps.

use molforge_core::cdxml::{write_cdxml, CdxmlExportOptions};
use molforge_core::io::write_xyz;
use molforge_core::layout2d::declash_aliphatic_only_2d;
use molforge_core::linter::lint_molecule;
use molforge_core::model::Molecule;
use molforge_core::presets::build_preset;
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
                "atom_count": cur.atoms.len(),
                "bond_count": cur.bonds.len(),
                "elements": elements
            }))
        });
    }

    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn(
            "load_preset",
            move |id: &str| -> Result<Dynamic, Box<EvalAltResult>> {
                let loaded = build_preset(id).ok_or_else(|| {
                    Box::new(EvalAltResult::ErrorRuntime(
                        Dynamic::from(format!(
                            "unknown preset '{id}'; valid presets include benzene, caffeine, water, methane, ethanol, aspirin"
                        )),
                        rhai::Position::NONE,
                    ))
                })?;
                let summary = json!({
                    "name": loaded.name,
                    "atom_count": loaded.atoms.len(),
                    "bond_count": loaded.bonds.len()
                });
                *m.borrow_mut() = loaded;
                Ok(json_to_dynamic(&summary))
            },
        );
    }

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

    {
        let m = Rc::clone(&shared_mol);
        engine.register_fn("export_xyz", move || -> String { write_xyz(&m.borrow()) });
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
                    "Use only documented host functions: mol_info(), mol_name(), atom_count(), bond_count(), load_preset(id), lint(), declash_2d(passes), export_xyz(), export_cdxml().".to_string(),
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
