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
    assert_eq!(parsed["mcp"]["code_mode"]["host_function_count"], 33);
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
