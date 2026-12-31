//! End-to-end binary CLI smoke tests for `molforge-server` (`v0.21.0`).

use serde_json::Value;
use std::fs;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_molforge-server")
}

#[test]
fn cli_doctor_and_version_succeed() {
    let ver = Command::new(bin()).arg("--version").output().expect("run --version");
    assert!(ver.status.success());
    let ver_str = String::from_utf8_lossy(&ver.stdout);
    assert!(ver_str.contains("molforge-server 0."));

    let doc = Command::new(bin()).arg("--doctor").output().expect("run --doctor");
    assert!(doc.status.success());
    let parsed: Value = serde_json::from_slice(&doc.stdout).expect("doctor json");
    assert_eq!(parsed["mcp"]["code_mode"]["host_function_count"], 36);
}

#[test]
fn cli_eval_inspect_and_convert_roundtrip() {
    let tmp = std::env::temp_dir().join(format!("molforge_cli_v021_{}", std::process::id()));
    let _ = fs::create_dir_all(&tmp);
    let xyz_path = tmp.join("benzene.xyz");
    let mol_path = tmp.join("benzene.mol");
    let cdxml_path = tmp.join("benzene.cdxml");

    // 1) --eval generates benzene XYZ directly
    let eval_out = Command::new(bin())
        .args([
            "--eval",
            r#"load_preset("benzene"); #{ formula: formula(), rings: ring_count(), xyz: export_xyz() }"#,
        ])
        .output()
        .expect("run --eval");
    assert!(eval_out.status.success());
    let eval_json: Value = serde_json::from_slice(&eval_out.stdout).expect("eval json");
    assert_eq!(eval_json["ok"], true);
    assert_eq!(eval_json["value"]["rings"], 1);
    let xyz_str = eval_json["value"]["xyz"].as_str().expect("xyz string");
    fs::write(&xyz_path, xyz_str).expect("write xyz");

    // 2) --inspect reads XYZ file and reports formula + ring count
    let insp_out = Command::new(bin())
        .args(["--inspect", xyz_path.to_str().expect("path")])
        .output()
        .expect("run --inspect");
    assert!(insp_out.status.success());
    let insp_json: Value = serde_json::from_slice(&insp_out.stdout).expect("inspect json");
    assert_eq!(insp_json["ok"], true);
    assert_eq!(insp_json["atom_count"], 12);
    assert_eq!(insp_json["ring_count"], 1);

    // 3) --convert XYZ -> MOL -> CDXML
    let c1 = Command::new(bin())
        .args([
            "--convert",
            xyz_path.to_str().expect("xyz"),
            mol_path.to_str().expect("mol"),
        ])
        .output()
        .expect("convert xyz->mol");
    assert!(c1.status.success());
    let c1_json: Value = serde_json::from_slice(&c1.stdout).expect("c1 json");
    assert_eq!(c1_json["ok"], true);
    assert_eq!(c1_json["atom_count"], 12);

    let c2 = Command::new(bin())
        .args([
            "--convert",
            mol_path.to_str().expect("mol"),
            cdxml_path.to_str().expect("cdxml"),
        ])
        .output()
        .expect("convert mol->cdxml");
    assert!(c2.status.success());
    let c2_json: Value = serde_json::from_slice(&c2.stdout).expect("c2 json");
    assert_eq!(c2_json["ok"], true);
    assert!(c2_json["bytes_written"].as_u64().unwrap_or(0) > 200);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn cli_bench_reports_structured_timings() {
    let out = Command::new(bin())
        .args(["--bench", "--iters", "5"])
        .output()
        .expect("run --bench");
    assert!(out.status.success());
    let j: Value = serde_json::from_slice(&out.stdout).expect("bench json");
    assert_eq!(j["ok"], true);
    assert_eq!(j["iterations"], 5);
    assert!(j["benchmarks_ms_per_op"]["cdxml_roundtrip"].is_number());
    assert!(j["benchmarks_ms_per_op"]["rhai_code_mode_eval"].is_number());
}

#[test]
fn cli_bench_large_system_reports_finite_timings() {
    let out = Command::new(bin())
        .args(["--bench", "--iters", "2"])
        .output()
        .expect("run --bench");
    assert!(out.status.success());
    let j: Value = serde_json::from_slice(&out.stdout).expect("bench json");
    assert_eq!(j["ok"], true);

    let large = &j["large_system"];
    assert_eq!(large["atom_count"], 2000);
    assert!(large["bond_count"].as_u64().unwrap_or(0) > 0);
    assert!(large["mforge_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(large["xyz_bytes"].as_u64().unwrap_or(0) > 0);

    let benches = &j["benchmarks_ms_per_op"];
    let keys = [
        "preset_build_caffeine",
        "cdxml_roundtrip",
        "lint_molecule",
        "declash_2d_2pass",
        "rhai_code_mode_eval",
        "infer_bonds_spatial_2000",
        "mforge_binary_export_2000",
        "xyz_geometry_export_2000",
    ];
    for key in keys {
        let v = benches[key].as_f64().unwrap_or(f64::NAN);
        assert!(v.is_finite() && v >= 0.0, "{key} must be finite non-negative, got {v}");
    }
}

#[test]
fn cli_screen_directory_generates_json_and_csv_reports() {
    let tmp = std::env::temp_dir().join(format!("molforge_screen_v023_{}", std::process::id()));
    let _ = fs::create_dir_all(&tmp);
    let b_xyz = tmp.join("01_benzene.xyz");
    let c_xyz = tmp.join("02_caffeine.xyz");
    let csv_out = tmp.join("screening.csv");

    for (preset, dst) in [("benzene", &b_xyz), ("caffeine", &c_xyz)] {
        let out = Command::new(bin())
            .args(["--eval", &format!(r#"load_preset("{preset}"); export_xyz()"#)])
            .output()
            .expect("export preset");
        assert!(out.status.success());
        let v: Value = serde_json::from_slice(&out.stdout).expect("json");
        fs::write(dst, v["value"].as_str().expect("xyz")).expect("write xyz");
    }

    let screen = Command::new(bin())
        .args([
            "--screen",
            tmp.to_str().expect("dir"),
            "--out",
            csv_out.to_str().expect("csv"),
        ])
        .output()
        .expect("run --screen");
    assert!(screen.status.success());
    let summary: Value = serde_json::from_slice(&screen.stdout).expect("summary json");
    assert_eq!(summary["ok"], true);
    assert_eq!(summary["total"], 2);
    assert_eq!(summary["passed"], 2);
    assert_eq!(summary["failed"], 0);
    assert_eq!(summary["format"], "csv");

    let csv_text = fs::read_to_string(&csv_out).expect("read csv");
    assert!(csv_text.contains("01_benzene.xyz"));
    assert!(csv_text.contains("02_caffeine.xyz"));
    assert!(csv_text.contains("C6H6"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn cli_verify_bundle_exit_codes() {
    use molforge_core::opv_ecosystem::{export_dynamol_run_bundle, verify_dynamol_run_bundle, MdBundleExportRequest};
    use molforge_core::presets;

    let tmp = std::env::temp_dir().join(format!("molforge_verify_cli_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let mol = presets::build_preset("benzene").expect("benzene");
    let res = export_dynamol_run_bundle(
        &mol,
        &tmp,
        &MdBundleExportRequest {
            engine: "dynamol".into(),
            include_lammps: true,
            ..Default::default()
        },
    )
    .expect("export bundle");

    // Sanity: the core verifier is green on the fresh bundle before CLI checks.
    let core_report = verify_dynamol_run_bundle(&tmp);
    assert!(core_report.ok, "core verifier must pass fresh bundle");

    // 1) Legal bundle -> exit 0 and structured JSON report.
    let good = Command::new(bin())
        .args(["--verify-bundle", tmp.to_str().expect("tmp path")])
        .output()
        .expect("run --verify-bundle good");
    assert!(good.status.success(), "good bundle must exit 0");
    let good_json: Value = serde_json::from_slice(&good.stdout).expect("good json");
    assert_eq!(good_json["ok"], true);
    assert!(good_json["checked_files"].as_u64().unwrap_or(0) >= 3);
    assert_eq!(good_json["mismatches"].as_u64().unwrap_or(999), 0);

    // 2) Tamper the .itp -> exit non-zero, mismatches >= 1.
    let itp_abs = res
        .files
        .iter()
        .find(|f| f.ends_with(".itp"))
        .cloned()
        .expect("itp path");
    let mut bytes = fs::read(&itp_abs).expect("read itp");
    bytes[0] ^= 0xFF;
    fs::write(&itp_abs, &bytes).expect("write tampered itp");

    let bad = Command::new(bin())
        .args(["--verify-bundle", tmp.to_str().expect("tmp path")])
        .output()
        .expect("run --verify-bundle bad");
    assert!(!bad.status.success(), "tampered bundle must exit non-zero");
    let bad_json: Value = serde_json::from_slice(&bad.stdout).expect("bad json");
    assert_eq!(bad_json["ok"], false);
    assert!(bad_json["mismatches"].as_u64().unwrap_or(0) >= 1);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn cli_screen_mixed_malformed_sdf_xyz_and_strict_mode() {
    let tmp = std::env::temp_dir().join(format!(
        "molforge_screen_mixed_v032_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("create tmp dir");

    // 1) Valid benzene XYZ + valid caffeine MOL
    let ok_xyz = tmp.join("01_benzene.xyz");
    let ok_mol = tmp.join("02_caffeine.mol");
    for (preset, cmd, dst) in [
        ("benzene", "export_xyz()", &ok_xyz),
        ("caffeine", "export_mol()", &ok_mol),
    ] {
        let out = Command::new(bin())
            .args(["--eval", &format!(r#"load_preset("{preset}"); {cmd}"#)])
            .output()
            .expect("export preset");
        assert!(out.status.success());
        let v: Value = serde_json::from_slice(&out.stdout).expect("json");
        fs::write(dst, v["value"].as_str().expect("payload")).expect("write valid mol");
    }

    // 2) Malformed XYZ (non-numeric count) + malformed SDF (empty / garbage) + unsupported .txt
    fs::write(
        tmp.join("03_bad.xyz"),
        "not_a_number\nbroken, \"quoted\"\nC NaN 0 0\n",
    )
    .expect("write bad xyz");
    fs::write(tmp.join("04_bad.sdf"), "corrupted_sdf_header\n\n\n$$$$")
        .expect("write bad sdf");
    fs::write(tmp.join("README.txt"), "ignore me").expect("write skipped txt");

    let csv_out = tmp.join("mixed.csv");

    // Default (non-strict) completes with exit 0 and full error breakdown
    let screen = Command::new(bin())
        .args([
            "--screen",
            tmp.to_str().expect("dir"),
            "--out",
            csv_out.to_str().expect("csv"),
        ])
        .output()
        .expect("run --screen mixed");
    assert!(screen.status.success(), "non-strict screen should exit 0");
    let summary: Value = serde_json::from_slice(&screen.stdout).expect("summary json");
    assert_eq!(summary["ok"], true);
    assert_eq!(summary["total"], 4);
    assert_eq!(summary["passed"], 2);
    assert_eq!(summary["failed"], 2);
    assert_eq!(summary["parse_failed"], 2);
    assert_eq!(summary["eval_failed"], 0);
    assert_eq!(summary["skipped"], 1);
    assert!(summary["elapsed_ms"].as_f64().unwrap_or(-1.0) >= 0.0);

    let csv_text = fs::read_to_string(&csv_out).expect("read mixed csv");
    let lines: Vec<&str> = csv_text.lines().collect();
    assert_eq!(lines.len(), 5, "header + 4 screened molecules");
    assert!(lines[0].contains("stage") && lines[0].contains("eval"));
    assert!(csv_text.contains("03_bad.xyz,false,parse,"));
    assert!(csv_text.contains("04_bad.sdf,false,parse,"));

    // Strict mode exits 1 and sets ok=false when any record fails
    let strict = Command::new(bin())
        .args(["--screen", tmp.to_str().expect("dir"), "--strict"])
        .output()
        .expect("run --screen --strict");
    assert!(
        !strict.status.success(),
        "--strict must exit non-zero when failed > 0"
    );
    let strict_json: Value = serde_json::from_slice(&strict.stdout).expect("strict json");
    assert_eq!(strict_json["ok"], false);
    assert_eq!(strict_json["strict"], true);
    assert_eq!(strict_json["parse_failed"], 2);
    assert_eq!(strict_json["rows"][2]["stage"], "parse");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn cli_screen_script_eval_success_and_eval_failure_isolation() {
    let tmp = std::env::temp_dir().join(format!(
        "molforge_screen_eval_v032_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("create tmp dir");

    let b_xyz = tmp.join("01_benzene.xyz");
    let out = Command::new(bin())
        .args(["--eval", r#"load_preset("benzene"); export_xyz()"#])
        .output()
        .expect("export benzene");
    let v: Value = serde_json::from_slice(&out.stdout).expect("json");
    fs::write(&b_xyz, v["value"].as_str().expect("xyz")).expect("write xyz");

    // 1) Valid script + --strict -> exit 0, eval value populated in CSV
    let csv_ok = tmp.join("ok.csv");
    let good = Command::new(bin())
        .args([
            "--screen",
            tmp.to_str().expect("dir"),
            "--script",
            "#{ atoms: atom_count(), rings: ring_count() }",
            "--out",
            csv_ok.to_str().expect("csv"),
            "--strict",
        ])
        .output()
        .expect("run --screen with valid script");
    assert!(good.status.success());
    let good_json: Value = serde_json::from_slice(&good.stdout).expect("good json");
    assert_eq!(good_json["ok"], true);
    assert_eq!(good_json["passed"], 1);
    assert_eq!(good_json["eval_failed"], 0);
    let csv_text = fs::read_to_string(&csv_ok).expect("read ok csv");
    assert!(csv_text.contains("\"\"atoms\"\":12") || csv_text.contains("atoms"));

    // 2) Runaway script capped by --max-ops 1000 -> eval_failed=1, stage="eval", --strict exits 1
    let bad = Command::new(bin())
        .args([
            "--screen",
            tmp.to_str().expect("dir"),
            "--script",
            "let i = 0; while i < 1000000 { i += 1; } i",
            "--max-ops",
            "1000",
            "--strict",
        ])
        .output()
        .expect("run --screen with runaway script");
    assert!(
        !bad.status.success(),
        "--strict must fail when Rhai script exceeds --max-ops"
    );
    let bad_json: Value = serde_json::from_slice(&bad.stdout).expect("bad json");
    assert_eq!(bad_json["ok"], false);
    assert_eq!(bad_json["passed"], 0);
    assert_eq!(bad_json["failed"], 1);
    assert_eq!(bad_json["parse_failed"], 0);
    assert_eq!(bad_json["eval_failed"], 1);
    assert_eq!(bad_json["rows"][0]["stage"], "eval");
    assert_eq!(bad_json["rows"][0]["formula"], "C6H6");
    assert!(
        bad_json["rows"][0]["error"]
            .as_str()
            .unwrap_or("")
            .contains('[')
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn cli_screen_recursive_nested_directories_sorted() {
    let tmp = std::env::temp_dir().join(format!(
        "molforge_screen_rec_v032_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    let donors = tmp.join("donors");
    let acceptors = tmp.join("acceptors");
    fs::create_dir_all(&donors).expect("mkdir donors");
    fs::create_dir_all(&acceptors).expect("mkdir acceptors");

    for (preset, dst) in [
        ("benzene", donors.join("b.xyz")),
        ("caffeine", acceptors.join("a.xyz")),
    ] {
        let out = Command::new(bin())
            .args(["--eval", &format!(r#"load_preset("{preset}"); export_xyz()"#)])
            .output()
            .expect("export preset");
        let v: Value = serde_json::from_slice(&out.stdout).expect("json");
        fs::write(dst, v["value"].as_str().expect("xyz")).expect("write xyz");
    }

    // Non-recursive on parent sees 0 files -> --strict exits 1
    let flat = Command::new(bin())
        .args(["--screen", tmp.to_str().expect("dir"), "--strict"])
        .output()
        .expect("run flat --screen --strict");
    assert!(!flat.status.success(), "--strict on empty dir must exit 1");
    let flat_json: Value = serde_json::from_slice(&flat.stdout).expect("flat json");
    assert_eq!(flat_json["total"], 0);
    assert_eq!(flat_json["ok"], false);

    // Recursive discovers both nested files in deterministic forward-slash sorted order
    let rec = Command::new(bin())
        .args(["--screen", tmp.to_str().expect("dir"), "--recursive", "--strict"])
        .output()
        .expect("run --screen --recursive --strict");
    assert!(rec.status.success());
    let rec_json: Value = serde_json::from_slice(&rec.stdout).expect("rec json");
    assert_eq!(rec_json["ok"], true);
    assert_eq!(rec_json["recursive"], true);
    assert_eq!(rec_json["total"], 2);
    assert_eq!(rec_json["passed"], 2);
    assert_eq!(rec_json["rows"][0]["file"], "acceptors/a.xyz");
    assert_eq!(rec_json["rows"][1]["file"], "donors/b.xyz");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn cli_screen_multi_record_sdf_expands_and_isolates_corrupt_record() {
    let tmp = std::env::temp_dir().join(format!(
        "molforge_screen_sdf_v034_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("mkdir tmp");

    let mut mol_blocks: Vec<String> = Vec::new();
    for preset in ["benzene", "caffeine"] {
        let out = Command::new(bin())
            .args(["--eval", &format!(r#"load_preset("{preset}"); export_mol()"#)])
            .output()
            .expect("export mol");
        assert!(out.status.success());
        let v: Value = serde_json::from_slice(&out.stdout).expect("json");
        mol_blocks.push(v["value"].as_str().expect("mol").to_string());
    }

    let multi_sdf = format!(
        "{}\n$$$$\ncorrupt_middle_entry\n\n\n$$$$\n{}\n$$$$\n",
        mol_blocks[0], mol_blocks[1]
    );
    fs::write(tmp.join("library.sdf"), multi_sdf).expect("write multi sdf");

    let out = Command::new(bin())
        .args(["--screen", tmp.to_str().expect("dir")])
        .output()
        .expect("run --screen multi sdf");
    assert!(out.status.success());
    let j: Value = serde_json::from_slice(&out.stdout).expect("screen json");
    assert_eq!(j["ok"], true);
    assert_eq!(j["total"], 3);
    assert_eq!(j["passed"], 2);
    assert_eq!(j["failed"], 1);
    assert_eq!(j["parse_failed"], 1);
    assert_eq!(j["eval_failed"], 0);
    assert_eq!(j["sdf_records_expanded"], 3);
    assert_eq!(j["rows"][0]["file"], "library.sdf#1");
    assert_eq!(j["rows"][0]["formula"], "C6H6");
    assert_eq!(j["rows"][1]["file"], "library.sdf#2");
    assert_eq!(j["rows"][1]["stage"], "parse");
    assert_eq!(j["rows"][2]["file"], "library.sdf#3");
    assert_eq!(j["rows"][2]["formula"], "C8H10N4O2");

    // --strict fails because middle SDF record failed to parse
    let strict = Command::new(bin())
        .args(["--screen", tmp.to_str().expect("dir"), "--strict"])
        .output()
        .expect("run --screen --strict");
    assert!(!strict.status.success());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn cli_screen_parallel_jobs_matches_sequential_deterministically() {
    let tmp = std::env::temp_dir().join(format!(
        "molforge_screen_jobs_v034_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("mkdir tmp");

    let mut mol_blocks: Vec<String> = Vec::new();
    for preset in ["benzene", "caffeine"] {
        let out = Command::new(bin())
            .args(["--eval", &format!(r#"load_preset("{preset}"); export_mol()"#)])
            .output()
            .expect("export mol");
        let v: Value = serde_json::from_slice(&out.stdout).expect("json");
        mol_blocks.push(v["value"].as_str().expect("mol").to_string());
    }
    let multi_sdf = format!(
        "{}\n$$$$\n{}\n$$$$\n{}\n$$$$\n{}\n$$$$\n",
        mol_blocks[0], mol_blocks[1], mol_blocks[0], mol_blocks[1]
    );
    fs::write(tmp.join("01_batch.sdf"), multi_sdf).expect("write sdf");

    let seq = Command::new(bin())
        .args([
            "--screen",
            tmp.to_str().expect("dir"),
            "--script",
            "atom_count()",
            "--jobs",
            "1",
            "--strict",
        ])
        .output()
        .expect("run --jobs 1");
    assert!(seq.status.success());
    let seq_json: Value = serde_json::from_slice(&seq.stdout).expect("seq json");

    let par = Command::new(bin())
        .args([
            "--screen",
            tmp.to_str().expect("dir"),
            "--script",
            "atom_count()",
            "--jobs",
            "4",
            "--strict",
        ])
        .output()
        .expect("run --jobs 4");
    assert!(par.status.success());
    let par_json: Value = serde_json::from_slice(&par.stdout).expect("par json");

    assert_eq!(par_json["jobs"], 4);
    assert_eq!(par_json["total"], 4);
    assert_eq!(par_json["passed"], 4);
    assert_eq!(par_json["rows"], seq_json["rows"]);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn cli_verify_bundle_fail_closed_zero_artifact_malformed_digest_and_schema() {
    use molforge_core::opv_ecosystem::{export_dynamol_run_bundle, MdBundleExportRequest};
    use molforge_core::presets;

    // 1) Missing directory argument -> exit code 2 + usage on stderr.
    let missing_arg = Command::new(bin())
        .args(["--verify-bundle"])
        .output()
        .expect("run --verify-bundle without dir");
    assert_eq!(missing_arg.status.code(), Some(2));
    let stderr_text = String::from_utf8_lossy(&missing_arg.stderr);
    assert!(
        stderr_text.contains("--verify-bundle"),
        "expected usage message, got: {stderr_text}"
    );

    let mol = presets::build_preset("benzene").expect("benzene");
    let export_case = |label: &str| {
        let dir = std::env::temp_dir().join(format!(
            "molforge_verify_cli_fc_{}_{}",
            label,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        export_dynamol_run_bundle(
            &mol,
            &dir,
            &MdBundleExportRequest {
                engine: "dynamol".into(),
                include_lammps: false,
                ..Default::default()
            },
        )
        .expect("export bundle");
        dir
    };

    // 2) Zero-artifact stripped bundle -> exit code 1, ok: false, checked_files == 0.
    let empty_dir = export_case("empty");
    let mut b_empty: Value =
        serde_json::from_str(&fs::read_to_string(empty_dir.join("bundle.json")).expect("read"))
            .expect("parse bundle");
    if let Some(obj) = b_empty.as_object_mut() {
        obj.remove("sha256_chain");
    }
    fs::write(
        empty_dir.join("bundle.json"),
        serde_json::to_string_pretty(&b_empty).expect("ser"),
    )
    .expect("write bundle");
    let mut p_empty: Value = serde_json::from_str(
        &fs::read_to_string(empty_dir.join("provenance.json")).expect("read"),
    )
    .expect("parse prov");
    if let Some(obj) = p_empty.as_object_mut() {
        obj.insert("artifacts".into(), serde_json::json!([]));
    }
    fs::write(
        empty_dir.join("provenance.json"),
        serde_json::to_string_pretty(&p_empty).expect("ser"),
    )
    .expect("write prov");

    let empty_out = Command::new(bin())
        .args(["--verify-bundle", empty_dir.to_str().expect("empty path")])
        .output()
        .expect("run --verify-bundle empty");
    assert_eq!(empty_out.status.code(), Some(1));
    let empty_json: Value = serde_json::from_slice(&empty_out.stdout).expect("empty json");
    assert_eq!(empty_json["ok"], false);
    assert_eq!(empty_json["checked_files"], 0);
    let empty_errs = empty_json["errors"].as_array().expect("errors array");
    assert!(
        empty_errs
            .iter()
            .filter_map(|v| v.as_str())
            .any(|s| s.contains("no verifiable artifact")),
        "expected zero-artifact diagnostic, got {empty_errs:?}"
    );
    let _ = fs::remove_dir_all(&empty_dir);

    // 3) Malformed SHA-256 digest -> exit code 1, ok: false, explicit invalid sha256 error.
    let bad_hash_dir = export_case("bad_hash");
    let mut p_bad: Value = serde_json::from_str(
        &fs::read_to_string(bad_hash_dir.join("provenance.json")).expect("read"),
    )
    .expect("parse prov");
    if let Some(arr) = p_bad.get_mut("artifacts").and_then(|v| v.as_array_mut()) {
        if let Some(first) = arr.first_mut().and_then(|v| v.as_object_mut()) {
            first.insert("sha256".into(), serde_json::json!("deadbeef-not-64-hex"));
        }
    }
    fs::write(
        bad_hash_dir.join("provenance.json"),
        serde_json::to_string_pretty(&p_bad).expect("ser"),
    )
    .expect("write prov");

    let bad_hash_out = Command::new(bin())
        .args([
            "--verify-bundle",
            bad_hash_dir.to_str().expect("bad hash path"),
        ])
        .output()
        .expect("run --verify-bundle bad_hash");
    assert_eq!(bad_hash_out.status.code(), Some(1));
    let bad_hash_json: Value = serde_json::from_slice(&bad_hash_out.stdout).expect("bad hash json");
    assert_eq!(bad_hash_json["ok"], false);
    let bad_hash_errs = bad_hash_json["errors"].as_array().expect("errors array");
    assert!(
        bad_hash_errs
            .iter()
            .filter_map(|v| v.as_str())
            .any(|s| s.contains("invalid sha256")),
        "expected invalid sha256 diagnostic, got {bad_hash_errs:?}"
    );
    let _ = fs::remove_dir_all(&bad_hash_dir);

    // 4) Unsupported v2 bundle schema -> exit code 1, ok: false, explicit schema error.
    let v2_dir = export_case("v2_schema");
    let mut b_v2: Value =
        serde_json::from_str(&fs::read_to_string(v2_dir.join("bundle.json")).expect("read"))
            .expect("parse bundle");
    if let Some(obj) = b_v2.as_object_mut() {
        obj.insert("schema".into(), serde_json::json!("dynamol.run_bundle.v2"));
    }
    fs::write(
        v2_dir.join("bundle.json"),
        serde_json::to_string_pretty(&b_v2).expect("ser"),
    )
    .expect("write bundle");

    let v2_out = Command::new(bin())
        .args(["--verify-bundle", v2_dir.to_str().expect("v2 path")])
        .output()
        .expect("run --verify-bundle v2");
    assert_eq!(v2_out.status.code(), Some(1));
    let v2_json: Value = serde_json::from_slice(&v2_out.stdout).expect("v2 json");
    assert_eq!(v2_json["ok"], false);
    let v2_errs = v2_json["errors"].as_array().expect("errors array");
    assert!(
        v2_errs
            .iter()
            .filter_map(|v| v.as_str())
            .any(|s| s.contains("unexpected bundle.json schema")),
        "expected schema diagnostic, got {v2_errs:?}"
    );
    let _ = fs::remove_dir_all(&v2_dir);
}
