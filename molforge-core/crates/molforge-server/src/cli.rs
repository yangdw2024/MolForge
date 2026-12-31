//! Headless single-binary CLI commands for `molforge-server`:
//! - `--eval <script> [--input <file>] [--max-ops <N>]`
//! - `--eval-file <path> [--input <file>] [--max-ops <N>]`
//! - `--inspect <file>`
//! - `--convert <in_file> <out_file>`
//! - `--verify-bundle <dir>`
//! - `--screen <dir> [--out <report.json|report.csv>] [--script <rhai>] [--recursive] [--strict] [--jobs <N>] [--max-ops <N>]`
//! - `--bench [--iters <N>]`

use crate::eval_vm;
use molforge_core::cdxml::{write_cdxml, CdxmlExportOptions};
use molforge_core::chemistry::validate_chemistry;
use molforge_core::io::{
    export_mforge_bytes, infer_bonds_spatial, open_by_extension, parse_mol_v2000,
    split_sdf_records, write_gjf, write_mol2, write_mol_v2000, write_orca_inp, write_pdb,
    write_poscar, write_xtb_input, write_xyz,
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

/// Deterministically build a 2,000+ atom linear carbon-oligomer for large-system
/// benchmarks. Coordinates encode a zig-zag backbone; bonds are intentionally left
/// empty so `infer_bonds_spatial` performs real O(N) spatial-hash bond perception.
fn build_large_system(atom_count: usize) -> Molecule {
    let mut mol = Molecule::new(format!("large-oligomer-{atom_count}"));
    for i in 0..atom_count {
        let x = i as f64 * 1.54;
        let y = if i % 2 == 0 { 0.0 } else { 0.89 };
        mol.push_atom(6, [x, y, 0.0], [x, y]);
    }
    mol.has_3d = true;
    mol
}

const SCREEN_SUPPORTED_EXTS: &[&str] = &[
    "xyz", "mol", "sdf", "pdb", "mol2", "cdxml", "gjf", "com", "mforge",
];
const SCREEN_MAX_DEPTH: usize = 16;

struct ScreenEntry {
    path: std::path::PathBuf,
    rel_name: String,
}

fn is_supported_screen_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|s| SCREEN_SUPPORTED_EXTS.contains(&s.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn collect_screen_files(root: &Path, recursive: bool) -> Result<(Vec<ScreenEntry>, usize), String> {
    let mut entries = Vec::new();
    let mut skipped = 0usize;
    let mut stack: Vec<(std::path::PathBuf, usize)> = vec![(root.to_path_buf(), 0)];

    while let Some((dir, depth)) = stack.pop() {
        let read_dir = fs::read_dir(&dir)
            .map_err(|e| format!("failed to read directory '{}': {e}", dir.display()))?;
        for item in read_dir {
            let Ok(ent) = item else {
                skipped += 1;
                continue;
            };
            let path = ent.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                skipped += 1;
                continue;
            };
            if meta.file_type().is_symlink() {
                skipped += 1;
                continue;
            }
            if meta.is_dir() {
                if recursive && depth < SCREEN_MAX_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if !meta.is_file() {
                skipped += 1;
                continue;
            }
            if !is_supported_screen_ext(&path) {
                skipped += 1;
                continue;
            }
            let rel_name = path
                .strip_prefix(root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| {
                    path.file_name()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| path.to_string_lossy().to_string())
                });
            entries.push(ScreenEntry { path, rel_name });
        }
    }

    entries.sort_by(|a, b| a.rel_name.cmp(&b.rel_name));
    Ok((entries, skipped))
}

fn escape_csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn render_screen_csv(rows: &[serde_json::Value]) -> String {
    let mut csv = String::from(
        "file,ok,stage,name,formula,molecular_weight,atom_count,bond_count,ring_count,geometry_shape,charge,multiplicity,chemistry_valid,lint_issues,eval,error\n",
    );
    for r in rows {
        let eval_cell = if r["eval"].is_null() {
            String::new()
        } else if let Some(s) = r["eval"].as_str() {
            escape_csv_cell(s)
        } else {
            escape_csv_cell(&r["eval"].to_string())
        };
        let line = format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            escape_csv_cell(r["file"].as_str().unwrap_or("")),
            r["ok"].as_bool().unwrap_or(false),
            escape_csv_cell(r["stage"].as_str().unwrap_or("")),
            escape_csv_cell(r["name"].as_str().unwrap_or("")),
            escape_csv_cell(r["formula"].as_str().unwrap_or("")),
            r["molecular_weight"]
                .as_f64()
                .map(|v| format!("{v:.3}"))
                .unwrap_or_default(),
            r["atom_count"]
                .as_u64()
                .map(|v| v.to_string())
                .unwrap_or_default(),
            r["bond_count"]
                .as_u64()
                .map(|v| v.to_string())
                .unwrap_or_default(),
            r["ring_count"]
                .as_u64()
                .map(|v| v.to_string())
                .unwrap_or_default(),
            escape_csv_cell(r["geometry_shape"].as_str().unwrap_or("")),
            r["charge"]
                .as_i64()
                .map(|v| v.to_string())
                .unwrap_or_default(),
            r["multiplicity"]
                .as_u64()
                .map(|v| v.to_string())
                .unwrap_or_default(),
            r["chemistry_valid"]
                .as_bool()
                .map(|v| v.to_string())
                .unwrap_or_default(),
            r["lint_issues"]
                .as_u64()
                .map(|v| v.to_string())
                .unwrap_or_default(),
            eval_cell,
            escape_csv_cell(r["error"].as_str().unwrap_or(""))
        );
        csv.push_str(&line);
    }
    csv
}

enum ScreenWorkSource {
    File(std::path::PathBuf),
    SdfRecord { chunk: String, fallback_name: String },
}

struct ScreenWorkItem {
    label: String,
    source: ScreenWorkSource,
}

enum ScreenOutcomeKind {
    Passed,
    ParseFailed,
    EvalFailed,
}

struct ScreenRowOutcome {
    kind: ScreenOutcomeKind,
    row: serde_json::Value,
}

fn expand_screen_work_items(entries: &[ScreenEntry]) -> (Vec<ScreenWorkItem>, usize) {
    let mut items: Vec<ScreenWorkItem> = Vec::with_capacity(entries.len());
    let mut sdf_records_expanded = 0usize;

    for entry in entries {
        let is_sdf = entry
            .path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case("sdf"))
            .unwrap_or(false);
        if is_sdf {
            if let Ok(text) = fs::read_to_string(&entry.path) {
                let records = split_sdf_records(&text);
                if records.len() > 1 {
                    sdf_records_expanded += records.len();
                    for (idx, chunk) in records.into_iter().enumerate() {
                        let label = format!("{}#{}", entry.rel_name, idx + 1);
                        let header_title = chunk.lines().next().map(str::trim).unwrap_or("");
                        let fallback_name = if !header_title.is_empty() {
                            header_title.to_string()
                        } else {
                            label.clone()
                        };
                        items.push(ScreenWorkItem {
                            label,
                            source: ScreenWorkSource::SdfRecord {
                                chunk: chunk.to_string(),
                                fallback_name,
                            },
                        });
                    }
                    continue;
                }
            }
        }
        items.push(ScreenWorkItem {
            label: entry.rel_name.clone(),
            source: ScreenWorkSource::File(entry.path.clone()),
        });
    }

    (items, sdf_records_expanded)
}

fn screen_single_item(
    item: &ScreenWorkItem,
    eval_script: Option<&str>,
    max_ops: u64,
) -> ScreenRowOutcome {
    let loaded = match &item.source {
        ScreenWorkSource::File(path) => {
            let p_str = path.to_string_lossy().to_string();
            load_molecule_from_path(&p_str)
        }
        ScreenWorkSource::SdfRecord {
            chunk,
            fallback_name,
        } => parse_mol_v2000(chunk, fallback_name)
            .map_err(|e| format!("failed to parse '{}': {e}", item.label)),
    };

    match loaded {
        Ok(mut mol) => {
            let (adj, edges) = build_covalent_graph(&mol);
            let rings = perceive_rings(&adj, &edges).len();
            let (charge, mult, _) = resolve_spin_state(&mol);
            let val = validate_chemistry(&mol);
            let lint = lint_molecule(&mol, &[]);
            let (kind, row_ok, stage, eval_val, err_msg) = match eval_script {
                Some(sc) => match eval_vm::eval_mol_script(sc, &mut mol, Some(max_ops)) {
                    Ok(o) => (ScreenOutcomeKind::Passed, true, "ok", Some(o.value), None),
                    Err(d) => {
                        let msg = format!("[{}] {}", d.code, d.message);
                        (
                            ScreenOutcomeKind::EvalFailed,
                            false,
                            "eval",
                            Some(d.to_json()),
                            Some(msg),
                        )
                    }
                },
                None => (ScreenOutcomeKind::Passed, true, "ok", None, None),
            };
            ScreenRowOutcome {
                kind,
                row: json!({
                    "file": item.label,
                    "ok": row_ok,
                    "stage": stage,
                    "name": mol.name,
                    "formula": formula(&mol),
                    "molecular_weight": (molecular_weight(&mol) * 1000.0).round() / 1000.0,
                    "atom_count": mol.atoms.len(),
                    "bond_count": mol.bonds.len(),
                    "ring_count": rings,
                    "geometry_shape": analyze_geometry_shape(&mol),
                    "charge": charge,
                    "multiplicity": mult,
                    "chemistry_valid": val.valid,
                    "lint_issues": lint.issues.len(),
                    "eval": eval_val,
                    "error": err_msg
                }),
            }
        }
        Err(err) => ScreenRowOutcome {
            kind: ScreenOutcomeKind::ParseFailed,
            row: json!({
                "file": item.label,
                "ok": false,
                "stage": "parse",
                "error": err
            }),
        },
    }
}

fn run_screen_cli(args: &[String]) -> i32 {
    let Some(dir_arg) = args.get(1) else {
        eprintln!(
            "usage: molforge-server --screen <dir> [--out <report.json|report.csv>] [--script <rhai>] [--recursive] [--strict] [--jobs <N>] [--max-ops <N>]"
        );
        return 2;
    };
    let mut out_path: Option<String> = None;
    let mut eval_script: Option<String> = None;
    let mut recursive = false;
    let mut strict = false;
    let mut jobs: usize = 1;
    let mut max_ops: u64 = 200_000;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => {
                let Some(p) = args.get(i + 1) else {
                    print_json(&json!({
                        "ok": false,
                        "error": "missing value for --out"
                    }));
                    return 2;
                };
                out_path = Some(p.clone());
                i += 2;
                continue;
            }
            "--script" | "-s" => {
                let Some(s) = args.get(i + 1) else {
                    print_json(&json!({
                        "ok": false,
                        "error": "missing value for --script"
                    }));
                    return 2;
                };
                eval_script = Some(s.clone());
                i += 2;
                continue;
            }
            "--jobs" | "-j" => {
                let Some(raw) = args.get(i + 1) else {
                    print_json(&json!({
                        "ok": false,
                        "error": "missing value for --jobs"
                    }));
                    return 2;
                };
                match raw.parse::<usize>() {
                    Ok(v) if v >= 1 => jobs = v.clamp(1, 16),
                    _ => {
                        print_json(&json!({
                            "ok": false,
                            "error": format!("invalid positive integer for --jobs: '{raw}'")
                        }));
                        return 2;
                    }
                }
                i += 2;
                continue;
            }
            "--max-ops" => {
                let Some(raw) = args.get(i + 1) else {
                    print_json(&json!({
                        "ok": false,
                        "error": "missing value for --max-ops"
                    }));
                    return 2;
                };
                match raw.parse::<u64>() {
                    Ok(v) => max_ops = v.clamp(1_000, 5_000_000),
                    Err(_) => {
                        print_json(&json!({
                            "ok": false,
                            "error": format!("invalid integer for --max-ops: '{raw}'")
                        }));
                        return 2;
                    }
                }
                i += 2;
                continue;
            }
            "--recursive" | "-r" => {
                recursive = true;
            }
            "--strict" | "--fail-on-error" => {
                strict = true;
            }
            other if other.starts_with('-') => {
                print_json(&json!({
                    "ok": false,
                    "error": format!("unknown --screen flag: '{other}'")
                }));
                return 2;
            }
            _ => {}
        }
        i += 1;
    }

    let t0 = std::time::Instant::now();
    let (entries, skipped) = match collect_screen_files(Path::new(dir_arg), recursive) {
        Ok(res) => res,
        Err(e) => {
            print_json(&json!({
                "ok": false,
                "error": e
            }));
            return 2;
        }
    };

    let (work_items, sdf_records_expanded) = expand_screen_work_items(&entries);
    let script_ref = eval_script.as_deref();

    let outcomes: Vec<ScreenRowOutcome> = if jobs <= 1 || work_items.len() <= 1 {
        work_items
            .iter()
            .map(|item| screen_single_item(item, script_ref, max_ops))
            .collect()
    } else {
        let next_idx = std::sync::atomic::AtomicUsize::new(0);
        let worker_count = jobs.min(work_items.len());
        let mut indexed: Vec<(usize, ScreenRowOutcome)> = Vec::with_capacity(work_items.len());
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(worker_count);
            for _ in 0..worker_count {
                handles.push(scope.spawn(|| {
                    let mut local = Vec::new();
                    loop {
                        let idx = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(item) = work_items.get(idx) else {
                            break;
                        };
                        local.push((idx, screen_single_item(item, script_ref, max_ops)));
                    }
                    local
                }));
            }
            for h in handles {
                if let Ok(part) = h.join() {
                    indexed.extend(part);
                }
            }
        });
        indexed.sort_by_key(|(idx, _)| *idx);
        indexed.into_iter().map(|(_, o)| o).collect()
    };

    let mut rows: Vec<serde_json::Value> = Vec::with_capacity(outcomes.len());
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut parse_failed = 0usize;
    let mut eval_failed = 0usize;

    for outcome in outcomes {
        match outcome.kind {
            ScreenOutcomeKind::Passed => passed += 1,
            ScreenOutcomeKind::ParseFailed => {
                parse_failed += 1;
                failed += 1;
            }
            ScreenOutcomeKind::EvalFailed => {
                eval_failed += 1;
                failed += 1;
            }
        }
        rows.push(outcome.row);
    }

    let elapsed_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 1000.0).round() / 1000.0;
    let overall_ok = if strict {
        failed == 0 && !rows.is_empty()
    } else {
        true
    };

    let report = json!({
        "ok": overall_ok,
        "version": env!("CARGO_PKG_VERSION"),
        "directory": dir_arg,
        "recursive": recursive,
        "strict": strict,
        "jobs": jobs,
        "sdf_records_expanded": sdf_records_expanded,
        "total": rows.len(),
        "passed": passed,
        "failed": failed,
        "parse_failed": parse_failed,
        "eval_failed": eval_failed,
        "skipped": skipped,
        "elapsed_ms": elapsed_ms,
        "rows": rows
    });

    if let Some(ref out_p) = out_path {
        let is_csv = Path::new(out_p)
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case("csv"))
            .unwrap_or(false);
        let payload = if is_csv {
            render_screen_csv(&rows)
        } else {
            serde_json::to_string_pretty(&report).unwrap_or_else(|_| report.to_string())
        };
        if let Err(e) = fs::write(out_p, payload) {
            print_json(&json!({
                "ok": false,
                "error": format!("failed to write report '{out_p}': {e}")
            }));
            return 2;
        }
        print_json(&json!({
            "ok": overall_ok,
            "directory": dir_arg,
            "output": out_p,
            "format": if is_csv { "csv" } else { "json" },
            "recursive": recursive,
            "strict": strict,
            "jobs": jobs,
            "sdf_records_expanded": sdf_records_expanded,
            "total": report["total"],
            "passed": passed,
            "failed": failed,
            "parse_failed": parse_failed,
            "eval_failed": eval_failed,
            "skipped": skipped,
            "elapsed_ms": elapsed_ms
        }));
    } else {
        print_json(&report);
    }

    if overall_ok { 0 } else { 1 }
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
        "--verify-bundle" => {
            let Some(dir_arg) = args.get(1) else {
                eprintln!("usage: molforge-server --verify-bundle <dir>");
                return Some(2);
            };
            let report = molforge_core::opv_ecosystem::verify_dynamol_run_bundle(Path::new(dir_arg));
            match serde_json::to_value(&report) {
                Ok(v) => print_json(&v),
                Err(e) => {
                    print_json(&json!({
                        "ok": false,
                        "error": format!("failed to serialize verification report: {e}")
                    }));
                    return Some(2);
                }
            }
            if report.ok {
                Some(0)
            } else {
                Some(1)
            }
        }
        "--screen" => Some(run_screen_cli(args)),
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

            let large_atom_count = 2000usize;
            let large_mol = build_large_system(large_atom_count);
            let mut bond_probe = large_mol.clone();
            infer_bonds_spatial(&mut bond_probe);
            let inferred_bond_count = bond_probe.bonds.len();

            let t_bonds = std::time::Instant::now();
            for _ in 0..iters {
                let mut m = large_mol.clone();
                infer_bonds_spatial(&mut m);
            }
            let bonds_ms = t_bonds.elapsed().as_secs_f64() * 1000.0;

            let t_bin = std::time::Instant::now();
            let mut mforge_bytes = 0usize;
            for _ in 0..iters {
                mforge_bytes = export_mforge_bytes(&large_mol).unwrap_or_default().len();
            }
            let bin_ms = t_bin.elapsed().as_secs_f64() * 1000.0;

            let t_xyz = std::time::Instant::now();
            let mut xyz_bytes = 0usize;
            for _ in 0..iters {
                xyz_bytes = write_xyz(&large_mol).len();
            }
            let xyz_ms = t_xyz.elapsed().as_secs_f64() * 1000.0;

            print_json(&json!({
                "ok": true,
                "version": env!("CARGO_PKG_VERSION"),
                "iterations": iters,
                "benchmarks_ms_per_op": {
                    "preset_build_caffeine": (preset_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "cdxml_roundtrip": (cdxml_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "lint_molecule": (lint_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "declash_2d_2pass": (declash_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "rhai_code_mode_eval": (eval_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "infer_bonds_spatial_2000": (bonds_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "mforge_binary_export_2000": (bin_ms / iters as f64 * 1000.0).round() / 1000.0,
                    "xyz_geometry_export_2000": (xyz_ms / iters as f64 * 1000.0).round() / 1000.0
                },
                "large_system": {
                    "atom_count": large_atom_count,
                    "bond_count": inferred_bond_count,
                    "mforge_bytes": mforge_bytes,
                    "xyz_bytes": xyz_bytes
                }
            }));
            Some(0)
        }
        _ => None,
    }
}
