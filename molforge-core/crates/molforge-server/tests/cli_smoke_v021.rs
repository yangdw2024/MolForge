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
