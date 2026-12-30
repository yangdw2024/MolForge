//! Headless single-binary CLI commands for `molforge-server`:
//! - `--eval <script> [--input <file>] [--max-ops <N>]`
//! - `--eval-file <path> [--input <file>] [--max-ops <N>]`
//! - `--inspect <file>`
//! - `--convert <in_file> <out_file>`

use crate::eval_vm;
use molforge_core::cdxml::{write_cdxml, CdxmlExportOptions};
use molforge_core::chemistry::validate_chemistry;
use molforge_core::io::{
    export_mforge_bytes, open_by_extension, write_gjf, write_mol2, write_mol_v2000,
    write_orca_inp, write_pdb, write_poscar, write_xtb_input, write_xyz,
};
use molforge_core::linter::lint_molecule;
use molforge_core::model::Molecule;
use molforge_core::presets::build_preset;
use molforge_core::summary::{
    analyze_geometry_shape, formula, molecular_weight, resolve_spin_state,
};
use molforge_core::topology::{build_covalent_graph, perceive_rings};
use serde_json::json;
use std::fs;
use std::path::Path;

fn load_molecule_from_path(path: &str) -> Result<Molecule, String> {
    let bytes = fs::read(path).map_err(|e| format!("failed to read '{path}': {e}"))?;
    open_by_extension(path, &bytes).map_err(|e| format!("failed to parse '{path}': {e}"))
}

fn export_molecule_to_path(mol: &Molecule, out_path: &str) -> Result<usize, String> {
    let ext = Path::new(out_path)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "mforge" {
        let bytes = export_mforge_bytes(mol).map_err(|e| format!("export mforge failed: {e}"))?;
        let n = bytes.len();
        fs::write(out_path, bytes).map_err(|e| format!("failed to write '{out_path}': {e}"))?;
        return Ok(n);
    }

    let text = match ext.as_str() {
        "xyz" => write_xyz(mol),
        "mol" | "sdf" => write_mol_v2000(mol),
        "pdb" => write_pdb(mol),
        "mol2" => write_mol2(mol),
        "poscar" | "vasp" => write_poscar(mol),
        "cdxml" => write_cdxml(
            mol,
            &CdxmlExportOptions {
                style: mol.style_2d,
                multipage: true,
                include_annotations: true,
            },
        ),
        "gjf" | "com" => {
            let (charge, mult, _) = resolve_spin_state(mol);
            write_gjf(mol, "B3LYP", "6-31G(d)", charge, mult, true)
        }
        "inp" => {
            let (charge, mult, _) = resolve_spin_state(mol);
            write_orca_inp(mol, "B3LYP", "def2-SVP", charge, mult, true)
        }
        "xtb" => {
            let (charge, mult, _) = resolve_spin_state(mol);
            write_xtb_input(mol, "GFN2-xTB", charge, mult)
        }
        other => {
            return Err(format!(
                "unsupported output extension '.{other}'; supported: .xyz, .mol, .sdf, .pdb, .mol2, .poscar, .cdxml, .gjf, .inp, .xtb, .mforge"
            ));
        }
    };

    let n = text.len();
    fs::write(out_path, text).map_err(|e| format!("failed to write '{out_path}': {e}"))?;
    Ok(n)
}

fn print_json(val: &serde_json::Value) {
    println!(
        "{}",
        serde_json::to_string_pretty(val).unwrap_or_else(|_| val.to_string())
    );
}

/// Inspect CLI arguments; returns `Some(exit_code)` if a one-shot CLI mode was handled.
pub fn try_handle_cli(args: &[String]) -> Option<i32> {
    if args.is_empty() {
        return None;
    }

    match args[0].as_str() {
        "--eval" | "--eval-file" => {
            let from_file = args[0] == "--eval-file";
            let Some(script_arg) = args.get(1) else {
                eprintln!("missing argument for {}", args[0]);
                return Some(2);
            };
            let script = if from_file {
                match fs::read_to_string(script_arg) {
                    Ok(s) => s,
                    Err(e) => {
                        print_json(&json!({
                            "ok": false,
                            "error": format!("failed to read script '{script_arg}': {e}")
                        }));
                        return Some(2);
                    }
                }
            } else {
                script_arg.clone()
            };

            let mut input_path: Option<String> = None;
            let mut max_ops: Option<u64> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--input" | "-i" => {
                        if let Some(p) = args.get(i + 1) {
                            input_path = Some(p.clone());
                            i += 2;
                            continue;
                        }
                    }
                    "--max-ops" => {
                        if let Some(n) = args.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
                            max_ops = Some(n);
                            i += 2;
                            continue;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }

            let mut mol = match input_path {
                Some(ref p) => match load_molecule_from_path(p) {
                    Ok(m) => m,
                    Err(e) => {
                        print_json(&json!({ "ok": false, "error": e }));
                        return Some(2);
                    }
                },
                None => build_preset("caffeine").unwrap_or_else(|| Molecule::new("Untitled")),
            };

            match eval_vm::eval_mol_script(&script, &mut mol, max_ops) {
                Ok(out) => {
                    print_json(&json!({
                        "ok": true,
                        "value": out.value,
                        "logs": out.logs,
                        "operations_cap": out.operations_cap,
                        "active_molecule": {
                            "name": mol.name,
                            "formula": formula(&mol),
                            "atom_count": mol.atoms.len(),
                            "bond_count": mol.bonds.len()
                        }
                    }));
                    Some(0)
                }
                Err(diag) => {
                    print_json(&json!({
                        "ok": false,
                        "diagnostic": diag.to_json()
                    }));
                    Some(2)
                }
            }
        }
        "--inspect" => {
            let Some(path) = args.get(1) else {
                eprintln!("usage: molforge-server --inspect <file>");
                return Some(2);
            };
            let mol = match load_molecule_from_path(path) {
                Ok(m) => m,
                Err(e) => {
                    print_json(&json!({ "ok": false, "error": e }));
                    return Some(2);
                }
            };
            let (adj, edges) = build_covalent_graph(&mol);
            let rings = perceive_rings(&adj, &edges).len();
            let (charge, mult, spin_label) = resolve_spin_state(&mol);
            let validation = validate_chemistry(&mol);
            let lint = lint_molecule(&mol, &[]);
            print_json(&json!({
                "ok": true,
                "path": path,
                "name": mol.name,
                "formula": formula(&mol),
                "molecular_weight": molecular_weight(&mol),
                "atom_count": mol.atoms.len(),
                "bond_count": mol.bonds.len(),
                "ring_count": rings,
                "geometry_shape": analyze_geometry_shape(&mol),
                "spin_state": {
                    "charge": charge,
                    "multiplicity": mult,
                    "label": spin_label
                },
                "chemistry_validation": validation,
                "lint": lint
            }));
            Some(0)
        }
        "--convert" => {
            let (Some(in_path), Some(out_path)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: molforge-server --convert <in_file> <out_file>");
                return Some(2);
            };
            let mol = match load_molecule_from_path(in_path) {
                Ok(m) => m,
                Err(e) => {
                    print_json(&json!({ "ok": false, "error": e }));
                    return Some(2);
                }
            };
            match export_molecule_to_path(&mol, out_path) {
                Ok(bytes_written) => {
                    print_json(&json!({
                        "ok": true,
                        "input": in_path,
                        "output": out_path,
                        "formula": formula(&mol),
                        "atom_count": mol.atoms.len(),
                        "bond_count": mol.bonds.len(),
                        "bytes_written": bytes_written
                    }));
                    Some(0)
                }
                Err(e) => {
                    print_json(&json!({ "ok": false, "error": e }));
                    Some(2)
                }
            }
        }
        "--bench" => {
            let iters: usize = args
                .windows(2)
                .find(|w| w[0] == "--iters" || w[0] == "-n")
                .and_then(|w| w[1].parse::<usize>().ok())
                .unwrap_or(50)
                .clamp(5, 5_000);

            let t_preset = std::time::Instant::now();
            for _ in 0..iters {
                let _ = build_preset("caffeine");
            }
            let preset_ms = t_preset.elapsed().as_secs_f64() * 1000.0;

            let mol = build_preset("caffeine").unwrap_or_else(|| Molecule::new("Untitled"));
            let cdxml_opts = CdxmlExportOptions {
                style: mol.style_2d,
                multipage: true,
                include_annotations: true,
            };

            let t_cdxml = std::time::Instant::now();
            for _ in 0..iters {
                let xml = write_cdxml(&mol, &cdxml_opts);
                let _ = molforge_core::cdxml::parse_cdxml(&xml, "caffeine");
            }
            let cdxml_ms = t_cdxml.elapsed().as_secs_f64() * 1000.0;

            let t_lint = std::time::Instant::now();
            for _ in 0..iters {
                let _ = lint_molecule(&mol, &[]);
            }
            let lint_ms = t_lint.elapsed().as_secs_f64() * 1000.0;

            let t_declash = std::time::Instant::now();
            for _ in 0..iters {
                let _ = molforge_core::layout2d::declash_aliphatic_only_2d(&mol, 2);
            }
            let declash_ms = t_declash.elapsed().as_secs_f64() * 1000.0;

            let t_eval = std::time::Instant::now();
            for _ in 0..iters {
                let mut m = mol.clone();
                let _ = eval_vm::eval_mol_script(
                    r#"#{ f: formula(), mw: molecular_weight(), r: ring_count() }"#,
                    &mut m,
                    Some(50_000),
                );
            }
            let eval_ms = t_eval.elapsed().as_secs_f64() * 1000.0;

            print_json(&json!({
                "ok": true,
                "version": env!("CARGO_PKG_VERSION"),
                "iterations": iters,
                "benchmarks_ms_per_op": {
                    "preset_build_caffeine": (preset_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "cdxml_roundtrip": (cdxml_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "lint_molecule": (lint_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "declash_2d_2pass": (declash_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "rhai_code_mode_eval": (eval_ms / iters as f64 * 1000.0).round() / 1000.0
                }
            }));
            Some(0)
        }
        _ => None,
    }
}
