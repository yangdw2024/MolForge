//! Adversarial + security regression suite for the Rhai Code Mode host-function
//! catalogue, the sandbox resource guards, malformed host-function inputs, and
//! the MCP / HTTP `/api/ai/doctor` contract (`v0.26.0`).
//!
//! These tests exercise the real `molforge_server` library API (no subprocess,
//! no fixtures) so every assertion is deterministic and panic-free by design.

use molforge_core::model::Molecule;
use molforge_core::presets::build_preset;
use molforge_server::eval_vm::{eval_mol_script, host_api_catalog, EvalDiagnostic};
use molforge_server::mcp::{
    handle_jsonrpc_message, read_mcp_frame, write_mcp_frame, McpProtocol, McpSession, WireFraming,
    MAX_MCP_MESSAGE_BYTES,
};
use molforge_server::doctor_report;
use serde_json::{json, Value};

// ---------------------------------------------------------------------------
// 1. Catalogue completeness & consistency
// ---------------------------------------------------------------------------

#[test]
fn host_api_catalog_has_exactly_36_unique_well_formed_functions() {
    let catalog = host_api_catalog();
    assert_eq!(catalog.len(), 36, "catalogue must contain exactly 36 functions");

    let mut seen = std::collections::HashSet::new();
    for spec in &catalog {
        assert!(!spec.name.is_empty());
        assert!(
            seen.insert(spec.name),
            "duplicate host function name: {}",
            spec.name
        );
        assert!(!spec.category.is_empty(), "{} has empty category", spec.name);
        assert!(!spec.signature.is_empty(), "{} has empty signature", spec.name);
        assert!(!spec.summary.is_empty(), "{} has empty summary", spec.name);
    }

    // The doctor payload exposes the same 36 names under `host_functions`.
    let report = doctor_report();
    let names = report["mcp"]["code_mode"]["host_functions"]
        .as_array()
        .expect("host_functions array");
    assert_eq!(names.len(), 36);
    assert_eq!(report["mcp"]["code_mode"]["host_function_count"], 36);
}

#[test]
fn host_catalog_signature_is_reconstructed_from_params_and_return_type() {
    let allowed_types: &[&str] = &["string", "int", "float", "bool"];
    for spec in host_api_catalog() {
        let args = spec
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, p.param_type))
            .collect::<Vec<_>>()
            .join(", ");
        let reconstructed = format!("{}({}) -> {}", spec.name, args, spec.return_type);
        assert_eq!(
            reconstructed, spec.signature,
            "signature mismatch for {}",
            spec.name
        );
        assert!(
            !spec.return_type.is_empty(),
            "{} has an empty return_type",
            spec.name
        );
        for p in spec.params {
            assert!(
                allowed_types.contains(&p.param_type),
                "{}:{} has unsupported param_type '{}'",
                spec.name,
                p.name,
                p.param_type
            );
            assert!(
                !p.name.is_empty(),
                "{} has a parameter with an empty name",
                spec.name
            );
        }
    }
}

#[test]
fn every_catalogued_function_resolves_in_the_real_rhai_engine() {
    // Correct arity/type with dummy values: the engine must NOT report
    // `EVAL_UNKNOWN_HOST_FN`, otherwise we have an orphan doc or a missing
    // registration.
    let invocations: &[(&str, &str)] = &[
        ("atom_count", "atom_count()"),
        ("bond_count", "bond_count()"),
        ("mol_name", "mol_name()"),
        ("mol_info", "mol_info()"),
        ("list_presets", "list_presets()"),
        ("load_preset", "load_preset(\"benzene\")"),
        ("formula", "formula()"),
        ("molecular_weight", "molecular_weight()"),
        ("geometry_shape", "geometry_shape()"),
        ("planarity", "planarity()"),
        ("spin_state", "spin_state()"),
        ("lint", "lint()"),
        ("validate_chemistry", "validate_chemistry()"),
        ("perceive_aromaticity", "perceive_aromaticity()"),
        ("stereocenters", "stereocenters()"),
        ("check_2d_3d_sync", "check_2d_3d_sync()"),
        ("infer_bonds", "infer_bonds()"),
        ("ring_count", "ring_count()"),
        ("torsions", "torsions()"),
        ("declash_2d", "declash_2d(2)"),
        ("import_xyz", "import_xyz(\"\", \"x\")"),
        ("import_mol", "import_mol(\"\", \"x\")"),
        ("import_pdb", "import_pdb(\"\", \"x\")"),
        ("import_cdxml", "import_cdxml(\"\", \"x\")"),
        ("export_xyz", "export_xyz()"),
        ("export_mol", "export_mol()"),
        ("export_pdb", "export_pdb()"),
        ("export_mol2", "export_mol2()"),
        ("export_poscar", "export_poscar()"),
        ("export_cdxml", "export_cdxml()"),
        ("export_gjf", "export_gjf(\"\", \"\", 0, 1, false)"),
        ("export_orca", "export_orca(\"\", \"\", 0, 1, false)"),
        ("export_xtb", "export_xtb(\"\", 0, 1)"),
        ("screen_sdf", "screen_sdf(\"\", 10)"),
        ("load_sdf_record", "load_sdf_record(\"\", 1)"),
        ("export_sdf_subset", "export_sdf_subset(\"\", \"1\")"),
    ];
    assert_eq!(invocations.len(), host_api_catalog().len());

    for (name, invocation) in invocations {
        let mut mol = build_preset("benzene").expect("benzene preset");
        match eval_mol_script(invocation, &mut mol, Some(50_000)) {
            Ok(_) => {}
            Err(diag) => assert_ne!(
                diag.code, "EVAL_UNKNOWN_HOST_FN",
                "catalogued host function '{name}' is not registered in the Rhai engine"
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Rhai sandbox resource guards
// ---------------------------------------------------------------------------

#[test]
fn sandbox_fuel_limit_stops_infinite_loops_deterministically() {
    let mut mol = Molecule::new("empty");
    let script = "let i = 0; while true { i += 1; }";
    match eval_mol_script(script, &mut mol, Some(5_000)) {
        Ok(_) => panic!("infinite loop must trip the fuel limit"),
        Err(d) => {
            assert_eq!(d.code, "EVAL_FUEL_EXCEEDED");
            assert!(d.how_to_fix.contains("max_operations"));
        }
    }
}

#[test]
fn sandbox_expression_and_call_depth_bombs_return_clean_errors() {
    let mut mol = Molecule::new("empty");

    // Recursive call stack bomb (max function-call depth is 32).
    let recursive = "fn deep(n) { if n <= 0 { return 0; } deep(n - 1) } deep(500)";
    match eval_mol_script(recursive, &mut mol, Some(2_000_000)) {
        Ok(_) => panic!("recursive depth bomb must fail"),
        Err(d) => {
            assert!(!d.code.is_empty(), "depth error must carry a code");
            assert!(!d.message.is_empty(), "depth error must carry a message");
        }
    }

    // Deeply nested expression bomb (max expression depth is 64).
    let nested = format!("let x = {}1{};", "(".repeat(500), ")".repeat(500));
    match eval_mol_script(&nested, &mut mol, Some(2_000_000)) {
        Ok(_) => panic!("nested expression bomb must fail"),
        Err(d) => {
            assert!(!d.code.is_empty());
            assert!(!d.message.is_empty());
        }
    }
}

#[test]
fn sandbox_string_and_array_length_limits_are_enforced() {
    let mut mol = Molecule::new("empty");

    // Repeated concatenation grows past the 1 MiB `MAX_STRING_SIZE` cap before
    // fuel runs out.
    let string_bomb = "let s = \"\"; let i = 0; while i < 1000000 { s += \"aaaaaaaaaa\"; i += 1; }";
    match eval_mol_script(string_bomb, &mut mol, Some(2_000_000)) {
        Ok(_) => panic!("string bomb must trip the string-size cap"),
        Err(d) => {
            assert!(!d.code.is_empty());
            assert!(
                d.message.to_lowercase().contains("string"),
                "expected string-size error, got: {}",
                d.message
            );
        }
    }

    // 60k-element array exceeds the 50k `MAX_ARRAY_SIZE` cap before fuel runs out.
    let array_bomb = "let a = []; let i = 0; while i < 60000 { a.push(i); i += 1; }";
    match eval_mol_script(array_bomb, &mut mol, Some(2_000_000)) {
        Ok(_) => panic!("array bomb must trip the array-size cap"),
        Err(d) => {
            assert!(!d.code.is_empty());
            assert!(
                d.message.to_lowercase().contains("array") || d.message.to_lowercase().contains("blob"),
                "expected array-size error, got: {}",
                d.message
            );
        }
    }
}

#[test]
fn sandbox_syntax_error_returns_structured_diagnostic_with_line() {
    let mut mol = Molecule::new("empty");
    let script = "let a = 1;\nlet b = ;\nlet c = 3;\n";
    match eval_mol_script(script, &mut mol, None) {
        Ok(_) => panic!("syntax error must fail"),
        Err(d) => {
            assert_eq!(d.code, "EVAL_SYNTAX_ERROR");
            assert!(d.line.is_some(), "syntax diagnostic must include a line number");
            assert!(!d.how_to_fix.is_empty());
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Host-function malformed-input anti-crash
// ---------------------------------------------------------------------------

fn assert_clean_error(script: &str) -> EvalDiagnostic {
    let mut mol = build_preset("benzene").expect("benzene preset");
    match eval_mol_script(script, &mut mol, Some(200_000)) {
        Ok(_) => panic!("expected a clean error, got success for: {script}"),
        Err(d) => {
            assert!(!d.code.is_empty(), "error must carry a code");
            assert!(!d.message.is_empty(), "error must carry a message");
            d
        }
    }
}

/// Accepts either a clean error or a safe (panic-free) result — used for host
/// functions whose parsers are deliberately lenient (e.g. PDB treats trailing
/// garbage as no atoms rather than a hard failure).
fn assert_no_panic(script: &str) {
    let mut mol = build_preset("benzene").expect("benzene preset");
    match eval_mol_script(script, &mut mol, Some(200_000)) {
        Ok(_) => {}
        Err(d) => {
            assert!(!d.code.is_empty());
            assert!(!d.message.is_empty());
        }
    }
}

#[test]
fn host_functions_reject_malformed_inputs_without_panic() {
    // Unknown preset.
    let d = assert_clean_error("load_preset(\"definitely_not_a_preset\")");
    assert_eq!(d.code, "EVAL_RUNTIME_ERROR");
    assert!(d.message.contains("unknown preset"));

    // Invalid import payloads across strict parsers.
    assert_clean_error("import_mol(\"this is not a molfile\", \"bad\")");
    assert_clean_error("import_xyz(\"garbage\", \"bad\")");
    assert_clean_error("import_cdxml(\"<not-cdxml>\", \"bad\")");

    // PDB is lenient: garbage yields a safe empty molecule rather than a panic.
    assert_no_panic("import_pdb(\"garbage\", \"bad\")");

    // Illegal element symbol inside a structurally valid XYZ.
    let unknown_element = assert_clean_error("import_xyz(\"1\\n\\nXx 0 0 0\\n\", \"bad\")");
    assert!(unknown_element.message.contains("Xx"));
}

#[test]
fn host_functions_survive_nan_coordinates_and_empty_molecules() {
    let mut mol = build_preset("benzene").expect("benzene preset");

    // NaN/Inf coordinates must not panic downstream geometry queries.
    let nan_script = "import_xyz(\"2\\n\\nC 0 0 0\\nC NaN NaN NaN\\n\", \"nan\"); planarity()";
    match eval_mol_script(nan_script, &mut mol, Some(200_000)) {
        Ok(_) => {}
        Err(d) => {
            assert!(!d.code.is_empty());
            assert!(!d.message.is_empty());
        }
    }

    // Empty molecule is a valid state: atom_count() must return 0, no panic.
    let empty_script = "import_xyz(\"0\\n\\n\", \"empty\"); atom_count()";
    match eval_mol_script(empty_script, &mut mol, Some(200_000)) {
        Ok(out) => assert_eq!(out.value.as_i64(), Some(0)),
        Err(d) => panic!("empty molecule must be valid: {}: {}", d.code, d.message),
    }
}

#[test]
fn host_functions_clamp_out_of_range_numeric_arguments() {
    let mut mol = build_preset("benzene").expect("benzene preset");
    // declash_2d clamps max_passes into [1,10]; export_gjf clamps charge into
    // [-32,32] and multiplicity into [1,16]. None of these may panic.
    let script = "#{ d: declash_2d(999999), gjf: export_gjf(\"B3LYP\", \"6-31G(d)\", 99999, -99999, true) }";
    let out = eval_mol_script(script, &mut mol, Some(500_000)).expect("clamped call must succeed");
    assert!(out.value["d"].is_object());
    assert!(out.value["gjf"].as_str().map(|s| !s.is_empty()).unwrap_or(false));
}

// ---------------------------------------------------------------------------
// 4. MCP protocol & HTTP /api/ai/doctor contract
// ---------------------------------------------------------------------------

#[test]
fn mcp_dual_framing_and_protocol_negotiation() {
    // Content-Length framing round-trip.
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let wire = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
    let mut cursor = std::io::Cursor::new(wire.as_bytes());
    let (framing, payload) = read_mcp_frame(&mut cursor, MAX_MCP_MESSAGE_BYTES)
        .expect("io ok")
        .expect("frame");
    assert_eq!(framing, WireFraming::ContentLength);
    assert_eq!(payload.expect("valid payload"), body);

    // Newline framing round-trip.
    let mut cursor = std::io::Cursor::new(b"{\"jsonrpc\":\"2.0\"}\n".to_vec());
    let (framing, payload) = read_mcp_frame(&mut cursor, MAX_MCP_MESSAGE_BYTES)
        .expect("io ok")
        .expect("frame");
    assert_eq!(framing, WireFraming::Newline);
    assert_eq!(payload.expect("valid payload"), "{\"jsonrpc\":\"2.0\"}");

    // Protocol negotiation across all supported versions + fallback.
    assert_eq!(McpProtocol::negotiate(Some("2024-11-05")).as_str(), "2024-11-05");
    assert_eq!(McpProtocol::negotiate(Some("2025-06-18")).as_str(), "2025-06-18");
    assert_eq!(McpProtocol::negotiate(Some("2025-11-25")).as_str(), "2025-11-25");
    assert_eq!(McpProtocol::negotiate(Some("2030-01-01")).as_str(), "2025-11-25");
    assert_eq!(McpProtocol::negotiate(None).as_str(), "2024-11-05");
    assert!(McpProtocol::V2025_11_25.supports_structured_content());
    assert!(!McpProtocol::V2024_11_05.supports_structured_content());
}

#[test]
fn mcp_initialization_doctor_and_unknown_method_rejection() {
    let mut session = McpSession::new();

    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}});
    let resp = handle_jsonrpc_message(&init, &mut session).expect("init response");
    assert_eq!(resp["result"]["protocolVersion"], "2025-11-25");

    // Unknown method is rejected with -32601.
    let unknown = json!({"jsonrpc":"2.0","id":2,"method":"tools/does_not_exist"});
    let resp = handle_jsonrpc_message(&unknown, &mut session).expect("unknown method response");
    assert_eq!(resp["error"]["code"], -32601);

    // molforge_doctor over MCP exposes the 36-entry catalogue.
    let doc = json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"molforge_doctor","arguments":{}}});
    let resp = handle_jsonrpc_message(&doc, &mut session).expect("doctor response");
    assert_eq!(resp["result"]["isError"], false);
    assert_eq!(
        resp["result"]["structuredContent"]["code_mode_catalog"]
            .as_array()
            .map(|a| a.len()),
        Some(36)
    );
}

#[test]
fn write_mcp_frame_emits_content_length_and_newline_wire_forms() {
    let mut out = Vec::new();
    write_mcp_frame(&mut out, WireFraming::ContentLength, &json!({"ok": true}))
        .expect("write content-length");
    let text = String::from_utf8(out).expect("utf8");
    assert!(text.starts_with("Content-Length: "));

    let mut out = Vec::new();
    write_mcp_frame(&mut out, WireFraming::Newline, &json!({"ok": true}))
        .expect("write newline");
    let text = String::from_utf8(out).expect("utf8");
    assert!(text.ends_with('\n'));
    assert!(!text.contains("Content-Length"));
}

// --- Subprocess helpers for the CLI / HTTP end-to-end contracts. -----------

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_molforge-server")
}

struct ChildGuard(std::process::Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct TempDirGuard(std::path::PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind ephemeral port")
        .local_addr()
        .expect("local addr")
        .port()
}

fn http_get(port: u16, path: &str, token: Option<&str>) -> Result<String, String> {
    use std::io::{Read, Write};
    let mut stream =
        std::net::TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let host = format!("127.0.0.1:{port}");
    let mut req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    if let Some(tok) = token {
        req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf).to_string();
    Ok(text
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .unwrap_or(text))
}

fn http_post_raw(
    port: u16,
    path: &str,
    token: Option<&str>,
    payload: &[u8],
) -> Result<(u16, String), String> {
    use std::io::{Read, Write};
    let mut stream =
        std::net::TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let host = format!("127.0.0.1:{port}");
    let mut req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        payload.len()
    );
    if let Some(tok) = token {
        req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(payload).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf).to_string();
    let (headers, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| "missing HTTP status".to_string())?;
    Ok((status, body.to_string()))
}

fn http_post_json(
    port: u16,
    path: &str,
    token: Option<&str>,
    body: &Value,
) -> Result<(u16, String), String> {
    let payload = serde_json::to_vec(body).map_err(|e| e.to_string())?;
    http_post_raw(port, path, token, &payload)
}

fn spawn_authenticated_http_server(token: &'static str) -> (u16, ChildGuard) {
    let port = free_port();
    let child = std::process::Command::new(bin())
        .env("MOLFORGE_HOST", "127.0.0.1")
        .env("MOLFORGE_PORT", port.to_string())
        .env("MOLFORGE_AUTH_TOKEN", token)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn authenticated server");
    let guard = ChildGuard(child);

    for _ in 0..200 {
        if http_get(port, "/api/health", None).is_ok() {
            return (port, guard);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("server did not become ready on port {port}");
}

#[test]
fn doctor_cli_outputs_the_code_mode_catalog() {
    let out = std::process::Command::new(bin())
        .arg("--doctor")
        .output()
        .expect("run --doctor");
    assert!(out.status.success());
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("doctor json");
    assert_eq!(parsed["code_mode_catalog"].as_array().map(|a| a.len()), Some(36));
    assert_eq!(parsed["mcp"]["code_mode"]["host_function_count"], 36);
}

#[test]
fn doctor_cli_catalog_entries_carry_params_and_return_type() {
    let out = std::process::Command::new(bin())
        .arg("--doctor")
        .output()
        .expect("run --doctor");
    assert!(out.status.success());
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("doctor json");
    let catalog = parsed["code_mode_catalog"].as_array().expect("catalog array");

    // Every catalogue entry exposes both the structured parameter list and the
    // return type (an empty `params` array for zero-argument functions).
    for entry in catalog {
        assert!(
            entry.get("params").is_some(),
            "{} is missing its params field",
            entry["name"]
        );
        assert!(
            entry.get("return_type").is_some(),
            "{} is missing its return_type field",
            entry["name"]
        );
        assert!(entry["return_type"].as_str().is_some_and(|s| !s.is_empty()));
    }

    // Spot-check the 5-argument Gaussian exporter: each parameter must carry a
    // default value so the desktop form can pre-fill and generate a legal call.
    let gjf = catalog
        .iter()
        .find(|e| e["name"] == "export_gjf")
        .expect("export_gjf entry");
    let params = gjf["params"].as_array().expect("export_gjf params");
    assert_eq!(params.len(), 5, "export_gjf must expose exactly 5 parameters");
    for p in params {
        assert!(
            p.get("default_value").is_some() && p["default_value"].is_string(),
            "export_gjf parameter is missing a default_value: {p}"
        );
    }
    assert_eq!(gjf["return_type"], "string");
}


#[test]
fn mcp_stdio_rejects_invalid_json_rpc_with_parse_error() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};

    let mut child = Command::new(bin())
        .arg("--mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn --mcp");

    {
        let mut stdin = child.stdin.take().expect("stdin");
        stdin.write_all(b"{this is not valid json}\n").expect("write");
        stdin.flush().expect("flush");
    }

    let stdout = child.stdout.take().expect("stdout");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let n = reader.read_line(&mut line).expect("read line");
    assert!(n > 0, "expected an error frame on stdout");
    let parsed: Value = serde_json::from_str(line.trim()).expect("error json");
    assert_eq!(parsed["error"]["code"], -32700);

    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn http_doctor_endpoint_returns_code_mode_catalog_and_requires_auth() {
    let port = free_port();
    let token = "test-token-v026";
    let child = std::process::Command::new(bin())
        .env("MOLFORGE_HOST", "127.0.0.1")
        .env("MOLFORGE_PORT", port.to_string())
        .env("MOLFORGE_AUTH_TOKEN", token)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn server");
    let _guard = ChildGuard(child);

    let mut ready = false;
    for _ in 0..200 {
        if http_get(port, "/api/health", None).is_ok() {
            ready = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(ready, "server did not become ready on port {port}");

    let body = http_get(port, "/api/ai/doctor", Some(token)).expect("doctor response");
    let parsed: Value = serde_json::from_str(body.trim()).expect("doctor json");
    assert_eq!(parsed["mcp"]["code_mode"]["host_function_count"], 36);
    assert_eq!(parsed["code_mode_catalog"].as_array().map(|a| a.len()), Some(36));

    // The HTTP contract mirrors the CLI: structured params + return_type per
    // catalogue entry, with a 5-argument export_gjf carrying defaults.
    let catalog = parsed["code_mode_catalog"].as_array().expect("catalog array");
    let gjf = catalog
        .iter()
        .find(|e| e["name"] == "export_gjf")
        .expect("export_gjf entry");
    assert_eq!(gjf["params"].as_array().map(|a| a.len()), Some(5));
    assert!(gjf["params"]
        .as_array()
        .map(|a| a.iter().all(|p| p.get("default_value").is_some()))
        .unwrap_or(false));
    assert_eq!(gjf["return_type"], "string");

    let unauth = http_get(port, "/api/ai/doctor", None).expect("unauth response");
    assert!(unauth.contains("unauthorized"));
}

#[test]
fn http_opv_verify_bundle_requires_auth_and_detects_tampering() {
    use molforge_core::opv_ecosystem::{export_dynamol_run_bundle, MdBundleExportRequest};
    use std::fs;

    let port = free_port();
    let token = "test-token-opv-bundle-v026";
    let child = std::process::Command::new(bin())
        .env("MOLFORGE_HOST", "127.0.0.1")
        .env("MOLFORGE_PORT", port.to_string())
        .env("MOLFORGE_AUTH_TOKEN", token)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn server");
    let _guard = ChildGuard(child);

    let mut ready = false;
    for _ in 0..200 {
        if http_get(port, "/api/health", None).is_ok() {
            ready = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(ready, "server did not become ready on port {port}");

    let (status, _) = http_post_json(port, "/api/opv/verify-bundle", None, &json!({
        "bundle_dir": "relative-bundle"
    }))
    .expect("unauthenticated verify response");
    assert_eq!(status, 401);

    let (status, _) = http_post_json(port, "/api/opv/verify-bundle", Some(token), &json!({}))
        .expect("missing bundle_dir response");
    assert_eq!(status, 400);
    let (status, _) = http_post_json(
        port,
        "/api/opv/verify-bundle",
        Some(token),
        &json!({ "bundle_dir": "../escape" }),
    )
    .expect("traversal response");
    assert_eq!(status, 400);

    let tmp = std::env::temp_dir().join(format!(
        "molforge_http_opv_verify_{}_{}",
        std::process::id(),
        port
    ));
    let _ = fs::remove_dir_all(&tmp);
    let mol = molforge_core::presets::build_preset("benzene").expect("benzene preset");
    let exported = export_dynamol_run_bundle(
        &mol,
        &tmp,
        &MdBundleExportRequest {
            engine: "dynamol".into(),
            include_lammps: true,
            ..Default::default()
        },
    )
    .expect("export bundle");
    let bundle_dir = tmp.to_str().expect("temporary bundle path");

    let (status, body) = http_post_json(
        port,
        "/api/opv/verify-bundle",
        Some(token),
        &json!({ "bundle_dir": bundle_dir }),
    )
    .expect("fresh bundle response");
    assert_eq!(status, 200);
    let parsed: Value = serde_json::from_str(&body).expect("fresh bundle json");
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["report"]["ok"], true);
    assert!(parsed["report"]["checked_files"].as_u64().unwrap_or(0) > 0);
    assert!(parsed["report"]["schema_versions"]
        .as_array()
        .is_some_and(|schemas| schemas.iter().any(|s| s == "dynamol.run_bundle.v1")));

    let frame = exported
        .files
        .iter()
        .find(|path| path.ends_with("frame.gro"))
        .expect("exported bundle contains frame.gro");
    let mut bytes = fs::read(frame).expect("read frame.gro");
    assert!(!bytes.is_empty(), "frame.gro must not be empty");
    bytes[0] ^= 0x01;
    fs::write(frame, bytes).expect("tamper frame.gro");

    let (status, body) = http_post_json(
        port,
        "/api/opv/verify-bundle",
        Some(token),
        &json!({ "bundle_dir": bundle_dir }),
    )
    .expect("tampered bundle response");
    assert_eq!(status, 200);
    let parsed: Value = serde_json::from_str(&body).expect("tampered bundle json");
    assert_eq!(parsed["report"]["ok"], false);
    assert!(parsed["report"]["mismatches"].as_u64().unwrap_or(0) >= 1);

    fs::remove_dir_all(&tmp).expect("remove temporary bundle");
}

#[test]
fn http_opv_verify_bundle_fail_closed_on_malformed_requests_and_corrupt_manifests() {
    use molforge_core::opv_ecosystem::{export_dynamol_run_bundle, MdBundleExportRequest};
    use std::fs;

    let port = free_port();
    let token = "test-token-opv-bundle-fail-closed";
    let child = std::process::Command::new(bin())
        .env("MOLFORGE_HOST", "127.0.0.1")
        .env("MOLFORGE_PORT", port.to_string())
        .env("MOLFORGE_AUTH_TOKEN", token)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn server");
    let _guard = ChildGuard(child);

    let mut ready = false;
    for _ in 0..200 {
        if http_get(port, "/api/health", None).is_ok() {
            ready = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(ready, "server did not become ready on port {port}");

    // 1) Malformed JSON body -> HTTP 400
    let (status, _) = http_post_raw(
        port,
        "/api/opv/verify-bundle",
        Some(token),
        b"{not-valid-json",
    )
    .expect("malformed json response");
    assert_eq!(status, 400);

    // 2) Empty / whitespace / NUL-byte / protected system paths -> HTTP 400
    for bad_dir in [
        "",
        "   \t\n  ",
        "C:\\tmp\\foo\0bar",
        "C:\\Windows\\System32",
        "/etc",
    ] {
        let (status, _) = http_post_json(
            port,
            "/api/opv/verify-bundle",
            Some(token),
            &json!({ "bundle_dir": bad_dir }),
        )
        .expect("bad dir response");
        assert_eq!(status, 400, "expected HTTP 400 for bundle_dir={bad_dir:?}");
    }

    let base_tmp = std::env::temp_dir().join(format!(
        "molforge_http_opv_fail_closed_{}_{}",
        std::process::id(),
        port
    ));
    let _ = fs::remove_dir_all(&base_tmp);

    // 3) Non-existent absolute directory -> HTTP 200 with report.ok == false & errors
    let missing_dir = base_tmp.join("missing_bundle");
    let (status, body) = http_post_json(
        port,
        "/api/opv/verify-bundle",
        Some(token),
        &json!({ "bundle_dir": missing_dir.to_str().expect("missing path") }),
    )
    .expect("missing dir response");
    assert_eq!(status, 200);
    let missing_parsed: Value = serde_json::from_str(&body).expect("missing dir json");
    assert_eq!(missing_parsed["ok"], true);
    assert_eq!(missing_parsed["report"]["ok"], false);
    assert!(
        !missing_parsed["report"]["errors"]
            .as_array()
            .expect("errors array")
            .is_empty(),
        "missing bundle directory must report errors"
    );

    let export_case = |suffix: &str| {
        let dir = base_tmp.join(suffix);
        let mol = molforge_core::presets::build_preset("benzene").expect("benzene preset");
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

    // 4) Zero-artifact stripped bundle -> report.ok == false, checked_files == 0
    let empty_dir = export_case("zero_artifacts");
    let mut b_empty: Value = serde_json::from_str(
        &fs::read_to_string(empty_dir.join("bundle.json")).expect("read bundle.json"),
    )
    .expect("parse bundle.json");
    if let Some(obj) = b_empty.as_object_mut() {
        obj.remove("sha256_chain");
    }
    fs::write(
        empty_dir.join("bundle.json"),
        serde_json::to_string_pretty(&b_empty).expect("serialize bundle.json"),
    )
    .expect("write bundle.json");
    let mut p_empty: Value = serde_json::from_str(
        &fs::read_to_string(empty_dir.join("provenance.json")).expect("read provenance"),
    )
    .expect("parse provenance");
    if let Some(obj) = p_empty.as_object_mut() {
        obj.insert("artifacts".into(), json!([]));
    }
    fs::write(
        empty_dir.join("provenance.json"),
        serde_json::to_string_pretty(&p_empty).expect("serialize provenance"),
    )
    .expect("write provenance");
    let (status, body) = http_post_json(
        port,
        "/api/opv/verify-bundle",
        Some(token),
        &json!({ "bundle_dir": empty_dir.to_str().expect("empty path") }),
    )
    .expect("zero artifacts response");
    assert_eq!(status, 200);
    let empty_parsed: Value = serde_json::from_str(&body).expect("zero artifacts json");
    assert_eq!(empty_parsed["report"]["ok"], false);
    assert_eq!(empty_parsed["report"]["checked_files"], 0);
    assert!(
        empty_parsed["report"]["errors"]
            .as_array()
            .expect("errors array")
            .iter()
            .filter_map(|v| v.as_str())
            .any(|s| s.contains("no verifiable artifact")),
        "expected zero-artifact diagnostic, got {:?}",
        empty_parsed["report"]["errors"]
    );

    // 5) Malformed SHA-256 digest -> report.ok == false, explicit invalid sha256 error
    let bad_hash_dir = export_case("bad_hash");
    let mut p_bad: Value = serde_json::from_str(
        &fs::read_to_string(bad_hash_dir.join("provenance.json")).expect("read provenance"),
    )
    .expect("parse provenance");
    if let Some(arr) = p_bad.get_mut("artifacts").and_then(|v| v.as_array_mut()) {
        if let Some(first) = arr.first_mut().and_then(|v| v.as_object_mut()) {
            first.insert("sha256".into(), json!("not-a-valid-64-char-hex-digest"));
        }
    }
    fs::write(
        bad_hash_dir.join("provenance.json"),
        serde_json::to_string_pretty(&p_bad).expect("serialize provenance"),
    )
    .expect("write provenance");
    let (status, body) = http_post_json(
        port,
        "/api/opv/verify-bundle",
        Some(token),
        &json!({ "bundle_dir": bad_hash_dir.to_str().expect("bad hash path") }),
    )
    .expect("bad hash response");
    assert_eq!(status, 200);
    let bad_hash_parsed: Value = serde_json::from_str(&body).expect("bad hash json");
    assert_eq!(bad_hash_parsed["report"]["ok"], false);
    assert!(
        bad_hash_parsed["report"]["errors"]
            .as_array()
            .expect("errors array")
            .iter()
            .filter_map(|v| v.as_str())
            .any(|s| s.contains("invalid sha256")),
        "expected invalid sha256 diagnostic, got {:?}",
        bad_hash_parsed["report"]["errors"]
    );

    // 6) Unsupported v2 bundle schema -> report.ok == false, explicit schema error
    let v2_dir = export_case("v2_schema");
    let mut b_v2: Value = serde_json::from_str(
        &fs::read_to_string(v2_dir.join("bundle.json")).expect("read bundle.json"),
    )
    .expect("parse bundle.json");
    if let Some(obj) = b_v2.as_object_mut() {
        obj.insert("schema".into(), json!("dynamol.run_bundle.v2"));
    }
    fs::write(
        v2_dir.join("bundle.json"),
        serde_json::to_string_pretty(&b_v2).expect("serialize bundle.json"),
    )
    .expect("write bundle.json");
    let (status, body) = http_post_json(
        port,
        "/api/opv/verify-bundle",
        Some(token),
        &json!({ "bundle_dir": v2_dir.to_str().expect("v2 path") }),
    )
    .expect("v2 schema response");
    assert_eq!(status, 200);
    let v2_parsed: Value = serde_json::from_str(&body).expect("v2 schema json");
    assert_eq!(v2_parsed["report"]["ok"], false);
    assert!(
        v2_parsed["report"]["errors"]
            .as_array()
            .expect("errors array")
            .iter()
            .filter_map(|v| v.as_str())
            .any(|s| s.contains("unexpected bundle.json schema")),
        "expected schema diagnostic, got {:?}",
        v2_parsed["report"]["errors"]
    );

    let _ = fs::remove_dir_all(&base_tmp);
}

#[test]
fn http_opv_export_md_bundle_enforces_auth_path_safety_and_roundtrips_with_verify() {
    use std::fs;

    let port = free_port();
    let token = "test-token-opv-export-md-bundle-v033";
    let child = std::process::Command::new(bin())
        .env("MOLFORGE_HOST", "127.0.0.1")
        .env("MOLFORGE_PORT", port.to_string())
        .env("MOLFORGE_AUTH_TOKEN", token)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn server");
    let _guard = ChildGuard(child);

    let mut ready = false;
    for _ in 0..200 {
        if http_get(port, "/api/health", None).is_ok() {
            ready = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(ready, "server did not become ready on port {port}");

    let (status, _) = http_post_json(
        port,
        "/api/opv/export_md_bundle",
        None,
        &json!({ "out_dir": "relative-bundle" }),
    )
    .expect("unauthenticated export response");
    assert_eq!(status, 401);

    let (status, _) = http_post_raw(
        port,
        "/api/opv/export_md_bundle",
        Some(token),
        b"{not-valid-json",
    )
    .expect("malformed export response");
    assert_eq!(status, 400);

    let windows_system32 = format!("{}{}", 'C', r":\Windows\System32");
    let nul_dir = format!("{}{}{}", 'C', r":\tmp\foo", '\0');
    let bad_dirs = [
        json!({}),
        json!({ "out_dir": "" }),
        json!({ "out_dir": "   \t\n  " }),
        json!({ "out_dir": "relative-bundle" }),
        json!({ "out_dir": "../escape" }),
        json!({ "out_dir": nul_dir }),
        json!({ "out_dir": windows_system32 }),
        json!({ "out_dir": "/etc" }),
    ];
    for body in bad_dirs {
        let (status, _) = http_post_json(
            port,
            "/api/opv/export_md_bundle",
            Some(token),
            &body,
        )
        .expect("bad export directory response");
        assert_eq!(status, 400, "expected HTTP 400 for body={body}");
    }

    let tmp = std::env::temp_dir().join(format!(
        "molforge_http_opv_export_md_bundle_{}_{}",
        std::process::id(),
        port
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("create temporary export directory");
    let _tmp_guard = TempDirGuard(tmp.clone());
    let out_dir = tmp.to_string_lossy().into_owned();

    let (status, body) = http_post_json(
        port,
        "/api/opv/export_md_bundle",
        Some(token),
        &json!({ "out_dir": out_dir }),
    )
    .expect("authenticated export response");
    assert_eq!(status, 200);
    let parsed: Value = serde_json::from_str(&body).expect("export response json");
    assert_eq!(parsed["ok"], true);

    let (status, body) = http_post_json(
        port,
        "/api/opv/verify-bundle",
        Some(token),
        &json!({ "bundle_dir": tmp.to_string_lossy() }),
    )
    .expect("verify exported bundle response");
    assert_eq!(status, 200);
    let verified: Value = serde_json::from_str(&body).expect("verify response json");
    assert_eq!(verified["ok"], true);
    assert_eq!(verified["report"]["ok"], true);
    assert!(verified["report"]["checked_files"].as_u64().unwrap_or(0) > 0);
}

#[test]
fn http_opv_handoff_enforces_auth_path_and_wavefunction_extension_safety() {
    use std::fs;

    let port = free_port();
    let token = "test-token-opv-handoff-v033";
    let child = std::process::Command::new(bin())
        .env("MOLFORGE_HOST", "127.0.0.1")
        .env("MOLFORGE_PORT", port.to_string())
        .env("MOLFORGE_AUTH_TOKEN", token)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn server");
    let _guard = ChildGuard(child);

    let mut ready = false;
    for _ in 0..200 {
        if http_get(port, "/api/health", None).is_ok() {
            ready = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(ready, "server did not become ready on port {port}");

    let (status, _) = http_post_json(
        port,
        "/api/opv/handoff",
        None,
        &json!({ "out_dir": "relative-handoff" }),
    )
    .expect("unauthenticated handoff response");
    assert_eq!(status, 401);

    let (status, _) = http_post_raw(
        port,
        "/api/opv/handoff",
        Some(token),
        b"{not-valid-json",
    )
    .expect("malformed handoff response");
    assert_eq!(status, 400);

    let windows_system32 = format!("{}{}", 'C', r":\Windows\System32");
    let bad_dirs = [
        json!({}),
        json!({ "out_dir": "" }),
        json!({ "out_dir": "   \t\n  " }),
        json!({ "out_dir": "relative-handoff" }),
        json!({ "out_dir": "../escape" }),
        json!({ "out_dir": windows_system32 }),
        json!({ "out_dir": "/etc" }),
    ];
    for body in bad_dirs {
        let (status, _) = http_post_json(port, "/api/opv/handoff", Some(token), &body)
            .expect("bad handoff directory response");
        assert_eq!(status, 400, "expected HTTP 400 for body={body}");
    }

    let tmp = std::env::temp_dir().join(format!(
        "molforge_http_opv_handoff_{}_{}",
        std::process::id(),
        port
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("create temporary handoff directory");
    let _tmp_guard = TempDirGuard(tmp.clone());
    let out_dir = tmp.to_string_lossy().into_owned();
    let disallowed_wavefunctions = [
        format!("{}{}", 'C', r":\tmp\evil.exe"),
        format!("{}{}", 'C', r":\tmp\secret.env"),
        "../escape.fchk".to_string(),
    ];
    for wavefunction_path in disallowed_wavefunctions {
        let (status, _) = http_post_json(
            port,
            "/api/opv/handoff",
            Some(token),
            &json!({
                "out_dir": out_dir,
                "wavefunction_path": wavefunction_path,
            }),
        )
        .expect("bad wavefunction response");
        assert_eq!(status, 400, "expected HTTP 400 for wavefunction_path");
    }

    let (status, body) = http_post_json(
        port,
        "/api/opv/handoff",
        Some(token),
        &json!({
            "out_dir": tmp.to_string_lossy(),
            "target": "molnova",
            "launch": false,
        }),
    )
    .expect("authenticated handoff response");
    assert_eq!(status, 200);
    let parsed: Value = serde_json::from_str(&body).expect("handoff response json");
    assert_eq!(parsed["ok"], true);
}

#[test]
fn http_opv_import_and_refine_itp_enforce_auth_and_reject_unsafe_includes() {
    let token = "test-token-opv-itp-v038";
    let (port, _guard) = spawn_authenticated_http_server(token);
    let import_path = "/api/opv/import_itp";
    let refine_path = "/api/opv/refine_itp";

    for path in [import_path, refine_path] {
        for auth in [None, Some("wrong-token-v038")] {
            let (status, _) = http_post_json(port, path, auth, &json!({})).expect("auth response");
            assert_eq!(status, 401, "expected auth failure for {path} with {auth:?}");
        }
    }

    for path in [import_path, refine_path] {
        let (status, _) = http_post_raw(port, path, Some(token), b"{not-valid-json")
            .expect("malformed JSON response");
        assert_eq!(status, 400, "malformed JSON must fail closed at {path}");
    }

    let (status, _) = http_post_json(port, import_path, Some(token), &json!({}))
        .expect("missing import field response");
    assert_eq!(status, 400);
    for body in [
        json!({}),
        json!({ "itp_text": "" }),
        json!({ "itp_text": "[ moleculetype ]\nX 3\n" }),
    ] {
        let (status, _) = http_post_json(port, import_path, Some(token), &body)
            .expect("invalid import response");
        assert_eq!(status, 400, "invalid import body must fail closed: {body}");
    }

    let unsafe_includes = [
        "#include \"/etc/passwd\"\n[ moleculetype ]\nX 3\n[ atoms ]\n1 ca 1 X C1 1 0.0 12.0\n",
        "#include \"C:\\Windows\\System32\\drivers\\etc\\hosts\"\n[ moleculetype ]\nX 3\n[ atoms ]\n1 ca 1 X C1 1 0.0 12.0\n",
        "#include \"../secret.itp\"\n[ moleculetype ]\nX 3\n[ atoms ]\n1 ca 1 X C1 1 0.0 12.0\n",
    ];
    for itp_text in unsafe_includes {
        let (status, _) = http_post_json(
            port,
            import_path,
            Some(token),
            &json!({ "itp_text": itp_text }),
        )
        .expect("unsafe include response");
        assert_eq!(status, 400, "unsafe include must fail closed: {itp_text}");
    }

    let valid_itp = "; Generated by Sobtop\n\
[ atomtypes ]\n\
ca 6 12.011 0.0 A 0.33997 0.35982\n\
[ moleculetype ]\n\
PM6 3\n\
[ atoms ]\n\
1 ca 1 PM6 C1 1 0.0 12.011\n\
[ bonds ]\n\
1 1 1 0.140 380000\n\
[ dihedrals ]\n\
1 1 1 1 3 0.0 0.0 0.0 0.0 0.0 0.0\n";
    let (status, body) = http_post_json(
        port,
        import_path,
        Some(token),
        &json!({ "itp_text": valid_itp }),
    )
    .expect("valid import response");
    assert_eq!(status, 200);
    let imported: Value = serde_json::from_str(&body).expect("valid import JSON");
    assert_eq!(imported["ok"], true);
    assert_eq!(imported["summary"]["moleculetype_name"], "PM6");
    assert_eq!(imported["summary"]["atom_count"], 1);

    let (status, body) = http_post_json(
        port,
        refine_path,
        Some(token),
        &json!({ "itp_text": valid_itp, "qc_couplings": {} }),
    )
    .expect("valid refine response");
    assert_eq!(status, 200);
    let refined: Value = serde_json::from_str(&body).expect("valid refine JSON");
    assert_eq!(refined["ok"], true);
    assert!(refined["result"]["refined_itp"].as_str().is_some());
}

#[test]
fn http_opv_batch_ingest_enforces_auth_and_fail_closed_validation() {
    let token = "test-token-opv-batch-v038";
    let (port, _guard) = spawn_authenticated_http_server(token);
    let path = "/api/opv/batch_ingest";

    let (status, _) = http_post_json(port, path, None, &json!({ "jsonl": "{}" }))
        .expect("unauthenticated batch response");
    assert_eq!(status, 401);
    let (status, _) = http_post_json(port, path, Some("wrong-token-v038"), &json!({}))
        .expect("invalid-token batch response");
    assert_eq!(status, 401);

    let (status, _) = http_post_raw(port, path, Some(token), b"{not-valid-json")
        .expect("malformed batch JSON response");
    assert_eq!(status, 400);
    for body in [
        json!({}),
        json!({ "jsonl": "" }),
        json!({ "payload": "   " }),
        json!({ "jsonl": "{}" }),
        json!({ "jsonl": "[{\"schema\":\"wrong.v1\"}]" }),
    ] {
        let (status, _) = http_post_json(port, path, Some(token), &body)
            .expect("invalid batch response");
        assert_eq!(status, 400, "invalid batch must fail closed: {body}");
    }

    let valid_record = json!({
        "schema": "opv.molecule.v1",
        "source": { "doi": "10.0000/sprint38", "confidence": 1.0 },
        "molecule": {
            "name": "Sprint38-Benzene",
            "role": "acceptor",
            "smiles": "c1ccccc1",
            "charge": 0,
            "multiplicity": 1
        },
        "device_metrics": {}
    });
    let (status, body) = http_post_json(
        port,
        path,
        Some(token),
        &json!({ "jsonl": valid_record.to_string() }),
    )
    .expect("valid batch response");
    assert_eq!(status, 200);
    let parsed: Value = serde_json::from_str(&body).expect("valid batch JSON");
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["report"]["total_records"], 1);
    assert_eq!(parsed["report"]["accepted_count"], 1);
    assert_eq!(parsed["report"]["rejected_count"], 0);
    assert_eq!(parsed["report"]["items"][0]["name"], "Sprint38-Benzene");
    assert_eq!(parsed["report"]["items"][0]["ok"], true);
}

fn http_get_with_status(
    port: u16,
    path: &str,
    token: Option<&str>,
) -> Result<(u16, String), String> {
    use std::io::{Read, Write};
    let mut stream =
        std::net::TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let host = format!("127.0.0.1:{port}");
    let mut req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    if let Some(tok) = token {
        req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf).to_string();
    let (head, body) = text
        .split_once("\r\n\r\n")
        .unwrap_or(("", text.as_str()));
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    Ok((status, body.to_string()))
}

#[test]
fn http_opv_ocsr_and_evap_slab_enforce_auth_and_fail_closed_validation() {
    let token = "test-token-opv-ocsr-slab-v039";
    let (port, _guard) = spawn_authenticated_http_server(token);

    // 1. /api/opv/ocsr_extract auth, malformed JSON, unsafe image_path, and valid manual_smiles
    let ocsr_path = "/api/opv/ocsr_extract";
    let (status, _) = http_post_json(port, ocsr_path, None, &json!({ "manual_smiles": "c1ccccc1" }))
        .expect("unauthenticated ocsr response");
    assert_eq!(status, 401);
    let (status, _) = http_post_json(
        port,
        ocsr_path,
        Some("wrong-token-v039"),
        &json!({ "manual_smiles": "c1ccccc1" }),
    )
    .expect("invalid-token ocsr response");
    assert_eq!(status, 401);

    let (status, _) = http_post_raw(port, ocsr_path, Some(token), b"{bad-json")
        .expect("malformed ocsr JSON response");
    assert_eq!(status, 400);

    let unsafe_image_paths = [
        "../escape.png".to_string(),
        format!("{}{}", 'C', r":\tmp\evil.exe"),
        format!("{}{}", 'C', r":\tmp\secret.env"),
        format!("{}{}", 'C', r":\Windows\System32\calc.png"),
        "bad\0name.png".to_string(),
    ];
    for image_path in unsafe_image_paths {
        let (status, _) = http_post_json(
            port,
            ocsr_path,
            Some(token),
            &json!({ "image_path": image_path }),
        )
        .expect("unsafe image_path ocsr response");
        assert_eq!(status, 400, "expected HTTP 400 for unsafe image_path");
    }

    let (status, body) = http_post_json(
        port,
        ocsr_path,
        Some(token),
        &json!({
            "manual_smiles": "c1ccccc1",
            "hint_name": "Sprint39-Benzene",
            "role": "acceptor",
            "apply": false,
        }),
    )
    .expect("valid ocsr response");
    assert_eq!(status, 200);
    let parsed: Value = serde_json::from_str(&body).expect("valid ocsr JSON");
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["applied"], false);
    assert!(parsed["report"].is_object());

    // 2. /api/opv/build_evap_slab_3d auth, malformed JSON, invalid XYZ, and valid slab build
    let slab_path = "/api/opv/build_evap_slab_3d";
    let (status, _) = http_post_json(port, slab_path, None, &json!({ "donor_count": 1 }))
        .expect("unauthenticated slab response");
    assert_eq!(status, 401);
    let (status, _) = http_post_json(
        port,
        slab_path,
        Some("wrong-token-v039"),
        &json!({ "donor_count": 1 }),
    )
    .expect("invalid-token slab response");
    assert_eq!(status, 401);

    let (status, _) = http_post_raw(port, slab_path, Some(token), b"{bad-json")
        .expect("malformed slab JSON response");
    assert_eq!(status, 400);

    for bad_body in [
        json!({ "donor_count": 1, "acceptor_count": 1, "acceptor_xyz": "not-valid-xyz" }),
        json!({ "donor_count": 1, "guest_count": 1, "guest_xyz": "not-valid-xyz" }),
    ] {
        let (status, _) = http_post_json(port, slab_path, Some(token), &bad_body)
            .expect("bad xyz slab response");
        assert_eq!(status, 400, "invalid XYZ payload must fail closed: {bad_body}");
    }

    let (status, body) = http_post_json(
        port,
        slab_path,
        Some(token),
        &json!({
            "donor_count": 1,
            "solvent_id": "cb",
            "solvent_count": 1,
            "target_density_g_cm3": 0.5,
            "vacuum_gap_ang": 20.0,
        }),
    )
    .expect("valid slab response");
    assert_eq!(status, 200);
    let slab_parsed: Value = serde_json::from_str(&body).expect("valid slab JSON");
    assert_eq!(slab_parsed["ok"], true);
    assert!(slab_parsed["report"].is_object());
}

#[test]
fn http_opv_lake_endpoints_enforce_auth_and_fail_closed_validation() {
    let token = "test-token-opv-lake-v039";
    let (port, _guard) = spawn_authenticated_http_server(token);

    // 1. GET /api/opv/lake/status
    let (status, _) =
        http_get_with_status(port, "/api/opv/lake/status", None).expect("unauth lake status");
    assert_eq!(status, 401);
    let (status, _) = http_get_with_status(port, "/api/opv/lake/status", Some("wrong-token"))
        .expect("bad-token lake status");
    assert_eq!(status, 401);
    let (status, body) =
        http_get_with_status(port, "/api/opv/lake/status", Some(token)).expect("ok lake status");
    assert_eq!(status, 200);
    let parsed: Value = serde_json::from_str(&body).expect("lake status JSON");
    assert_eq!(parsed["ok"], true);
    assert!(parsed["status"].is_object());

    // 2. POST /api/opv/lake/search
    let search_path = "/api/opv/lake/search";
    let (status, _) = http_post_json(port, search_path, None, &json!({ "query": "" }))
        .expect("unauth lake search");
    assert_eq!(status, 401);
    let (status, _) = http_post_raw(port, search_path, Some(token), b"{bad-json")
        .expect("malformed lake search");
    assert_eq!(status, 400);
    let (status, body) = http_post_json(
        port,
        search_path,
        Some(token),
        &json!({ "query": "", "role": "all", "limit": 5 }),
    )
    .expect("valid lake search");
    assert_eq!(status, 200);
    let search_parsed: Value = serde_json::from_str(&body).expect("lake search JSON");
    assert_eq!(search_parsed["ok"], true);
    assert!(search_parsed["result"].is_object());

    // 3. POST /api/opv/lake/load
    let load_path = "/api/opv/lake/load";
    let (status, _) = http_post_json(port, load_path, None, &json!({ "identifier": "Y6" }))
        .expect("unauth lake load");
    assert_eq!(status, 401);
    let (status, _) = http_post_raw(port, load_path, Some(token), b"{bad-json")
        .expect("malformed lake load");
    assert_eq!(status, 400);
    for bad_load in [
        json!({}),
        json!({ "identifier": "   " }),
        json!({ "identifier": "nonexistent-sprint39-mol-id" }),
    ] {
        let (status, _) = http_post_json(port, load_path, Some(token), &bad_load)
            .expect("invalid lake load");
        assert_eq!(status, 400, "invalid lake load must fail closed: {bad_load}");
    }

    // 4. POST /api/opv/lake/screen
    let screen_path = "/api/opv/lake/screen";
    let (status, _) =
        http_post_json(port, screen_path, None, &json!({})).expect("unauth lake screen");
    assert_eq!(status, 401);
    let (status, _) = http_post_raw(port, screen_path, Some(token), b"{bad-json")
        .expect("malformed lake screen");
    assert_eq!(status, 400);
    let (status, _) = http_post_json(port, screen_path, Some(token), &json!({ "limit": "bad" }))
        .expect("invalid type lake screen");
    assert_eq!(status, 400);
}

#[test]
fn http_opv_molecule_routes_enforce_auth_and_roundtrip_contracts() {
    let token = "test-token-opv-sprint41-molecule";
    let (port, _guard) = spawn_authenticated_http_server(token);
    let paths = [
        "/api/opv/export_molecule",
        "/api/opv/import_molecule",
        "/api/opv/build_dimer_3d",
        "/api/opv/build_blend_box_3d",
        "/api/opv/qc_couplings",
        "/api/opv/fit_dihedral_rb",
    ];

    for path in paths {
        let (status, _) = http_post_json(port, path, None, &json!({})).expect("unauthenticated response");
        assert_eq!(status, 401, "unauthenticated request must fail at {path}");
        let (status, _) = http_post_raw(port, path, Some(token), b"{not-valid-json")
            .expect("malformed JSON response");
        assert_eq!(status, 400, "malformed JSON must fail closed at {path}");
    }

    let (status, body) = http_post_json(
        port,
        "/api/opv/export_molecule",
        Some(token),
        &json!({ "role": "acceptor", "smiles": "c1ccccc1", "embed_xyz": true }),
    )
    .expect("authenticated molecule export response");
    assert_eq!(status, 200);
    let exported: Value = serde_json::from_str(&body).expect("export JSON");
    assert_eq!(exported["ok"], true);
    assert_eq!(exported["contract"]["schema"], "opv.molecule.v1");
    assert!(exported["contract"]["molecule"].is_object());

    let (status, body) = http_post_json(
        port,
        "/api/opv/import_molecule",
        Some(token),
        &json!({ "contract": exported["contract"].clone(), "apply": false }),
    )
    .expect("authenticated molecule import response");
    assert_eq!(status, 200);
    let imported: Value = serde_json::from_str(&body).expect("import JSON");
    assert_eq!(imported["ok"], true);
    assert_eq!(imported["applied"], false);
    assert!(imported["report"].is_object());

    for body in [
        json!({}),
        json!({ "contract": { "schema": "wrong.v1" } }),
        json!({ "contract": { "schema": "opv.molecule.v1", "molecule": {} } }),
    ] {
        let (status, _) = http_post_json(port, "/api/opv/import_molecule", Some(token), &body)
            .expect("invalid molecule import response");
        assert_eq!(status, 400, "invalid molecule contract must fail closed: {body}");
    }
}

#[test]
fn http_opv_3d_build_routes_reject_invalid_xyz_and_extreme_counts() {
    let token = "test-token-opv-sprint41-3d";
    let (port, _guard) = spawn_authenticated_http_server(token);

    let dimer = "/api/opv/build_dimer_3d";
    for body in [
        json!({ "acceptor_smiles": "not a smiles" }),
        json!({ "acceptor_scaffold": "not-a-scaffold" }),
        json!({ "d_pi_ang": -1.0 }),
    ] {
        let (status, _) = http_post_json(port, dimer, Some(token), &body).expect("invalid dimer response");
        assert!((400..500).contains(&status), "invalid dimer must be 4xx, got {status}: {body}");
    }
    let (status, body) = http_post_json(
        port,
        dimer,
        Some(token),
        &json!({ "acceptor_preset": "benzene", "d_pi_ang": 3.45, "slip_x_ang": 0.2 }),
    )
    .expect("valid dimer response");
    assert_eq!(status, 200);
    let dimer_json: Value = serde_json::from_str(&body).expect("dimer JSON");
    assert_eq!(dimer_json["ok"], true);
    assert!(dimer_json["report"].is_object());

    let blend = "/api/opv/build_blend_box_3d";
    for body in [
        json!({ "count_a": 0, "count_b": 0 }),
        json!({ "count_a": 257, "count_b": 0 }),
        json!({ "count_a": 1, "count_b": 1, "partner_xyz": "not-valid-xyz" }),
    ] {
        let (status, _) = http_post_json(port, blend, Some(token), &body).expect("invalid blend response");
        assert!((400..500).contains(&status), "invalid blend must be 4xx, got {status}: {body}");
    }
    let (status, body) = http_post_json(
        port,
        blend,
        Some(token),
        &json!({ "count_a": 1, "count_b": 1, "partner_preset": "benzene", "target_density_g_cm3": 0.35 }),
    )
    .expect("valid blend response");
    assert_eq!(status, 200);
    let blend_json: Value = serde_json::from_str(&body).expect("blend JSON");
    assert_eq!(blend_json["ok"], true);
    assert!(blend_json["report"].is_object());
}

#[test]
fn http_opv_qc_and_dihedral_routes_fail_closed_and_return_structured_results() {
    let token = "test-token-opv-sprint41-qc";
    let (port, _guard) = spawn_authenticated_http_server(token);
    let qc = "/api/opv/qc_couplings";
    let fit = "/api/opv/fit_dihedral_rb";

    for body in [json!({}), json!({ "out_dir": "relative" }), json!({ "out_dir": "../escape" })] {
        let (status, _) = http_post_json(port, qc, Some(token), &body).expect("invalid QC response");
        assert!((400..500).contains(&status), "invalid QC request must be 4xx, got {status}: {body}");
    }
    for body in [
        json!({}),
        json!({ "points": [] }),
        json!({ "points": [[0.0, 1.0], [60.0, 2.0], [120.0, 1.0], [180.0, "bad"]] }),
    ] {
        let (status, _) = http_post_json(port, fit, Some(token), &body).expect("invalid dihedral response");
        assert!((400..500).contains(&status), "invalid dihedral scan must be 4xx, got {status}: {body}");
    }

    let points = json!({
        "points": [[0.0, 1.0], [60.0, 2.0], [120.0, 1.0], [180.0, 0.0], [240.0, 1.0], [300.0, 2.0]],
        "energies_in_kcal": false,
    });
    let (status, body) = http_post_json(port, fit, Some(token), &points).expect("valid dihedral response");
    assert_eq!(status, 200);
    let fit_json: Value = serde_json::from_str(&body).expect("dihedral JSON");
    assert_eq!(fit_json["ok"], true);
    assert_eq!(fit_json["rb_coeffs_kj_mol"].as_array().map(Vec::len), Some(6));
    assert!(fit_json["rmse_kj_mol"].is_number());

    let tmp = std::env::temp_dir().join(format!("molforge_http_opv_sprint41_qc_{}", port));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("create QC temporary directory");
    let _tmp_guard = TempDirGuard(tmp.clone());
    let (status, body) = http_post_json(
        port,
        qc,
        Some(token),
        &json!({ "out_dir": tmp.to_string_lossy(), "xc": "b3lyp", "basis": "sto-3g", "write_fchk": false }),
    )
    .expect("authenticated QC response");
    assert!(status == 200 || (400..500).contains(&status), "QC route must never return 5xx: {status}");
    if status == 200 {
        let qc_json: Value = serde_json::from_str(&body).expect("QC JSON");
        assert_eq!(qc_json["ok"], true);
        assert!(qc_json["couplings"].is_object());
    } else {
        assert!(body.to_ascii_lowercase().contains("calchem"), "unexpected QC failure: {body}");
    }
}

#[test]
fn http_document_open_and_export_enforce_auth_path_safety_and_roundtrip() {
    let token = "test-token-http-document-sprint43";
    let (port, _server) = spawn_authenticated_http_server(token);
    let xyz = "1\nwater\nO 0.0 0.0 0.0\n";

    for path in ["/api/open", "/api/export"] {
        let (status, _) = http_post_json(port, path, None, &json!({})).expect("unauthenticated response");
        assert_eq!(status, 401, "unauthenticated request must fail at {path}");
    }

    for body in [
        json!({}),
        json!({ "path": "water.xyz" }),
        json!({ "path": "water.xyz", "content_base64": "%%%" }),
        json!({ "path": "../evil.exe", "content": xyz }),
        json!({ "path": "water.bat", "content": xyz }),
    ] {
        let (status, _) = http_post_json(port, "/api/open", Some(token), &body)
            .expect("invalid open response");
        assert_eq!(status, 400, "invalid open body must fail closed: {body}");
    }

    let (status, body) = http_post_json(
        port,
        "/api/open",
        Some(token),
        &json!({ "path": "water.xyz", "content": xyz }),
    )
    .expect("valid inline XYZ response");
    assert_eq!(status, 200);
    let opened: Value = serde_json::from_str(&body).expect("open JSON");
    assert_eq!(opened["ok"], true);
    assert!(opened["document"].is_object());

    for format in ["unsupported", "bat"] {
        let (status, _) = http_post_json(
            port,
            "/api/export",
            Some(token),
            &json!({ "format": format }),
        )
        .expect("unsupported export response");
        assert_eq!(status, 400, "unsupported export format must fail: {format}");
    }

    let (status, _) = http_post_json(
        port,
        "/api/export",
        Some(token),
        &json!({ "format": "xyz", "path": "../evil.xyz" }),
    )
    .expect("unsafe export path response");
    assert_eq!(status, 400);

    let tmp = std::env::temp_dir().join(format!("molforge_http_document_sprint43_{port}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("create document temp directory");
    let _tmp_guard = TempDirGuard(tmp.clone());
    for format in ["xyz", "mol", "cdxml"] {
        let output = tmp.join(format!("water.{format}"));
        let (status, body) = http_post_json(
            port,
            "/api/export",
            Some(token),
            &json!({ "format": format, "path": output }),
        )
        .expect("supported export response");
        assert_eq!(status, 200, "supported export must succeed: {format}: {body}");
        assert!(output.is_file(), "export must write the requested {format} file");
    }
}

#[test]
fn http_project_mforge_routes_enforce_auth_extension_safety_and_roundtrip() {
    let token = "test-token-http-project-sprint43";
    let (port, _server) = spawn_authenticated_http_server(token);
    let routes = [
        "/api/project/export_mforge_bytes",
        "/api/project/import_mforge_bytes",
        "/api/project/save_mforge",
        "/api/project/open_mforge",
    ];

    for path in routes {
        let (status, _) = http_post_json(port, path, None, &json!({})).expect("unauthenticated response");
        assert_eq!(status, 401, "unauthenticated request must fail at {path}");
    }

    for body in [
        json!({}),
        json!({ "base64": "%%%" }),
        json!({ "base64": "bm90IGEgbWZvcmdlIGZpbGU=" }),
    ] {
        let (status, _) = http_post_json(
            port,
            "/api/project/import_mforge_bytes",
            Some(token),
            &body,
        )
        .expect("invalid mforge import response");
        assert_eq!(status, 400, "invalid mforge bytes must fail closed: {body}");
    }

    for path in ["/api/project/save_mforge", "/api/project/open_mforge"] {
        for body in [
            json!({}),
            json!({ "path": "project.txt" }),
            json!({ "path": "../project.mforge" }),
        ] {
            let (status, _) = http_post_json(port, path, Some(token), &body)
                .expect("invalid mforge path response");
            assert_eq!(status, 400, "invalid mforge path must fail at {path}: {body}");
        }
    }

    let (status, body) = http_post_json(
        port,
        "/api/project/export_mforge_bytes",
        Some(token),
        &json!({}),
    )
    .expect("mforge export response");
    assert_eq!(status, 200);
    let exported: Value = serde_json::from_str(&body).expect("mforge export JSON");
    let encoded = exported["base64"].as_str().expect("mforge base64 payload");
    let (status, body) = http_post_json(
        port,
        "/api/project/import_mforge_bytes",
        Some(token),
        &json!({ "base64": encoded }),
    )
    .expect("mforge import response");
    assert_eq!(status, 200, "mforge bytes roundtrip failed: {body}");

    let tmp = std::env::temp_dir().join(format!("molforge_http_project_sprint43_{port}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("create project temp directory");
    let _tmp_guard = TempDirGuard(tmp.clone());
    let project_path = tmp.join("roundtrip.mforge");
    let (status, body) = http_post_json(
        port,
        "/api/project/save_mforge",
        Some(token),
        &json!({ "path": project_path }),
    )
    .expect("mforge save response");
    assert_eq!(status, 200, "mforge save failed: {body}");
    assert!(project_path.is_file());
    let (status, body) = http_post_json(
        port,
        "/api/project/open_mforge",
        Some(token),
        &json!({ "path": project_path }),
    )
    .expect("mforge open response");
    assert_eq!(status, 200, "mforge open failed: {body}");
    let opened: Value = serde_json::from_str(&body).expect("mforge open JSON");
    assert_eq!(opened["ok"], true);
    assert!(opened["document"].is_object());
}

#[test]
fn http_build_preset_and_smiles_enforce_auth_and_fail_closed_validation() {
    let token = "test-token-http-build-sprint43";
    let (port, _server) = spawn_authenticated_http_server(token);

    for path in ["/api/build/preset", "/api/build/smiles"] {
        let (status, _) = http_post_json(port, path, None, &json!({})).expect("unauthenticated response");
        assert_eq!(status, 401, "unauthenticated request must fail at {path}");
    }

    for body in [json!({}), json!({ "id": "" }), json!({ "id": "   " })] {
        let (status, _) = http_post_json(port, "/api/build/preset", Some(token), &body)
            .expect("invalid preset response");
        assert_eq!(status, 400, "missing or empty preset id must fail: {body}");
    }
    let (status, _) = http_post_json(
        port,
        "/api/build/preset",
        Some(token),
        &json!({ "id": "not-a-real-preset" }),
    )
    .expect("unknown preset response");
    assert_eq!(status, 404);

    let (status, body) = http_post_json(
        port,
        "/api/build/preset",
        Some(token),
        &json!({ "id": "benzene" }),
    )
    .expect("benzene preset response");
    assert_eq!(status, 200);
    let preset: Value = serde_json::from_str(&body).expect("preset JSON");
    assert_eq!(preset["ok"], true);
    assert!(preset["document"].is_object());

    for smiles in ["", "   "] {
        let (status, _) = http_post_json(
            port,
            "/api/build/smiles",
            Some(token),
            &json!({ "smiles": smiles }),
        )
        .expect("empty SMILES response");
        assert_eq!(status, 400, "empty SMILES must fail closed");
    }
}

#[test]
fn http_workspace_group_a_enforces_auth_ssrf_and_secret_redaction() {
    let token = "test-token-http-workspace-group-a-sprint45";
    let (port, _server) = spawn_authenticated_http_server(token);

    let (status, _) = http_get_with_status(port, "/api/preferences", None).expect("preferences auth response");
    assert_eq!(status, 401);
    let (status, _) = http_post_raw(port, "/api/ai/chat", None, br#"{"prompt":"hello"}"#)
        .expect("AI auth response");
    assert_eq!(status, 401);

    let (status, _) = http_post_raw(port, "/api/preferences", Some(token), b"{bad json")
        .expect("malformed preferences response");
    assert_eq!(status, 400);
    for url in ["http://127.0.0.1:9", "https://localhost", "https://10.0.0.1"] {
        let (status, _) = http_post_json(port, "/api/preferences", Some(token), &json!({ "ai_base_url": url }))
            .expect("SSRF preferences response");
        assert_eq!(status, 400, "unsafe base_url must be rejected: {url}");
    }

    let (status, body) = http_post_json(
        port,
        "/api/preferences",
        Some(token),
        &json!({
            "ai_api_key": "super-secret-sprint45-key",
            "api_key": "legacy-secret-sprint45-key",
            "ai_base_url": ""
        }),
    )
    .expect("safe preference response");
    assert_eq!(status, 200);
    assert!(!body.contains("super-secret-sprint45-key"));
    assert!(!body.contains("legacy-secret-sprint45-key"));
    assert!(body.contains("\"ai_api_key\":\"****\""));
    assert!(body.contains("\"api_key\":\"****\""));
}

#[test]
fn http_workspace_group_b_rejects_unsafe_engine_and_skill_inputs() {
    let token = "test-token-http-workspace-group-b-sprint45";
    let (port, _server) = spawn_authenticated_http_server(token);
    for path in ["/api/engines/configure", "/api/engines/verify", "/api/skills/import"] {
        let (status, _) = http_post_json(port, path, None, &json!({})).expect("group B auth response");
        assert_eq!(status, 401, "unauthenticated request must fail at {path}");
    }

    let (status, _) = http_post_raw(port, "/api/engines/configure", Some(token), b"{bad json")
        .expect("malformed configure response");
    assert_eq!(status, 400);
    let system_drive = char::from(b'C');
    let invalid_executables = [
        "..\\escape\\gmx.exe".to_string(),
        format!("{system_drive}:\\temp\\not-gmx.exe"),
        format!("{system_drive}:\\temp\\gmx.exe\0tail"),
    ];
    for path in invalid_executables {
        let (status, _) = http_post_json(
            port,
            "/api/engines/configure",
            Some(token),
            &json!({ "tool_id": "gromacs", "executable_path": path }),
        )
        .expect("unsafe configure response");
        assert_eq!(status, 400, "unsafe executable path must fail: {path:?}");
    }
    let (status, _) = http_post_json(port, "/api/engines/verify", Some(token), &json!({}))
        .expect("missing verify id response");
    assert_eq!(status, 400);

    let markdown = "---\nname: sprint45-skill\ndescription: test skill\n---\n# Test\n";
    let (status, _) = http_post_json(
        port,
        "/api/skills/import",
        Some(token),
        &json!({ "markdown": markdown, "source": "../escape" }),
    )
    .expect("unsafe skill source response");
    assert_eq!(status, 400);
    let (status, _) = http_post_json(
        port,
        "/api/skills/import",
        Some(token),
        &json!({ "markdown": markdown, "source": "local://sprint45" }),
    )
    .expect("valid skill import response");
    assert_eq!(status, 200);
}

#[test]
fn http_workspace_group_c_fails_closed_and_roundtrips_provenance() {
    let token = "test-token-http-workspace-group-c-sprint45";
    let (port, _server) = spawn_authenticated_http_server(token);
    for path in [
        "/api/delivery/build_package",
        "/api/provenance/export",
        "/api/provenance/validate",
    ] {
        let (status, _) = http_post_json(port, path, None, &json!({})).expect("group C auth response");
        assert_eq!(status, 401, "unauthenticated request must fail at {path}");
    }

    let (status, _) = http_post_raw(port, "/api/provenance/export", Some(token), b"[]")
        .expect("malformed provenance response");
    assert_eq!(status, 400);
    let (status, _) = http_post_json(
        port,
        "/api/delivery/build_package",
        Some(token),
        &json!({ "input_paths": ["..\\outside.xyz"], "output_dir": std::env::temp_dir().join(format!("molforge_sprint45_output_{port}")) }),
    )
    .expect("unsafe delivery response");
    assert_eq!(status, 400);
    let (status, _) = http_post_json(
        port,
        "/api/provenance/validate",
        Some(token),
        &json!({ "schema_version": "molforge.provenance.v1", "structure": { "xyz_sha256": "bad" } }),
    )
    .expect("invalid provenance response");
    assert_eq!(status, 400);

    let tmp = std::env::temp_dir().join(format!("molforge_http_workspace_group_c_sprint45_{port}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("create provenance temporary directory");
    let _tmp_guard = TempDirGuard(tmp.clone());
    let (status, body) = http_post_json(
        port,
        "/api/provenance/export",
        Some(token),
        &json!({ "output_dir": tmp }),
    )
    .expect("authenticated provenance export response");
    assert_eq!(status, 200, "valid provenance export must succeed: {body}");
    let exported: Value = serde_json::from_str(&body).expect("provenance export JSON");
    let (status, validation_body) = http_post_json(
        port,
        "/api/provenance/validate",
        Some(token),
        &exported["bundle"],
    )
    .expect("authenticated provenance validation response");
    assert_eq!(status, 200, "valid provenance round-trip must succeed: {validation_body}");
    let validation: Value = serde_json::from_str(&validation_body).expect("validation JSON");
    assert_eq!(validation["valid"], true);
}

#[test]
fn http_edit_group_a_fails_closed_and_roundtrips_authenticated_geometry() {
    let token = "test-token-http-edit-group-a-sprint47";
    let (port, _server) = spawn_authenticated_http_server(token);
    for path in ["/api/edit/add_atom", "/api/edit/move_atom", "/api/edit/move_atoms_2d", "/api/edit/change_element"] {
        let (status, _) = http_post_json(port, path, None, &json!({})).expect("group A auth response");
        assert_eq!(status, 401, "unauthenticated edit must fail at {path}");
    }
    let (status, _) = http_post_raw(port, "/api/edit/add_atom", Some(token), b"{bad json")
        .expect("malformed add_atom response");
    assert_eq!(status, 400);
    for body in [
        json!({ "symbol": "not-an-element" }),
        json!({ "symbol": "C", "pos": [1.0e100, 0.0, 0.0] }),
        json!({ "symbol": "C", "bond_to": 4_294_967_296_u64 }),
    ] {
        let (status, _) = http_post_json(port, "/api/edit/add_atom", Some(token), &body)
            .expect("group A invalid edit response");
        assert_eq!(status, 400, "invalid add_atom must fail closed: {body}");
    }
    let (status, body) = http_post_json(port, "/api/edit/add_atom", Some(token), &json!({ "symbol": "C", "pos": [0.0, 0.0, 0.0] }))
        .expect("valid add_atom response");
    assert_eq!(status, 200, "valid add_atom failed: {body}");
    for body in [
        json!({ "atom_id": 99, "pos": [1.0, 2.0, 3.0] }),
        json!({ "atom_id": 0, "pos": [1.0e100, 2.0, 3.0] }),
        json!({ "atom_id": 0, "pos_2d": { "x": 1.0e100, "y": 2.0 } }),
    ] {
        let (status, _) = http_post_json(port, "/api/edit/move_atom", Some(token), &body)
            .expect("invalid move_atom response");
        assert_eq!(status, 400, "invalid move_atom must fail closed: {body}");
    }
    let (status, body) = http_post_json(port, "/api/edit/move_atom", Some(token), &json!({ "atom_id": 0, "pos": [1.0, 2.0, 3.0] }))
        .expect("valid move_atom response");
    assert_eq!(status, 200, "valid move_atom failed: {body}");
    assert_eq!(http_post_json(port, "/api/edit/change_element", Some(token), &json!({ "atom_id": 0, "symbol": "O" })).expect("change element").0, 200);
    assert_eq!(http_post_json(port, "/api/edit/undo", Some(token), &json!({})).expect("undo").0, 200);
    assert_eq!(http_post_json(port, "/api/edit/redo", Some(token), &json!({})).expect("redo").0, 200);
}

#[test]
fn http_edit_group_b_rejects_boundary_bonds_and_extreme_growth() {
    let token = "test-token-http-edit-group-b-sprint47";
    let (port, _server) = spawn_authenticated_http_server(token);
    for path in ["/api/edit/add_bond", "/api/edit/set_bond_order", "/api/edit/delete_bond", "/api/edit/add_ring", "/api/edit/add_chain", "/api/edit/insert_fragment"] {
        let (status, _) = http_post_json(port, path, None, &json!({})).expect("group B auth response");
        assert_eq!(status, 401, "unauthenticated edit must fail at {path}");
    }
    let (status, _) = http_post_raw(port, "/api/edit/add_bond", Some(token), b"{bad json")
        .expect("malformed add_bond response");
    assert_eq!(status, 400);
    for body in [json!({ "a": 0, "b": 0 }), json!({ "a": 0, "b": 99 }), json!({ "a": 0, "b": 1, "order": 9 })] {
        let (status, _) = http_post_json(port, "/api/edit/add_bond", Some(token), &body).expect("invalid bond response");
        assert_eq!(status, 400, "invalid bond must fail closed: {body}");
    }
    for (path, body) in [
        ("/api/edit/add_ring", json!({ "size": 255 })),
        ("/api/edit/add_chain", json!({ "length": 1_000_000_u64 })),
        ("/api/edit/insert_fragment", json!({ "fragment_id": "not-a-real-fragment" })),
    ] {
        let (status, _) = http_post_json(port, path, Some(token), &body).expect("boundary edit response");
        assert!(status == 400 || (path.ends_with("insert_fragment") && status == 404), "boundary must fail closed at {path}: {status}");
    }
    assert_eq!(http_post_json(port, "/api/edit/add_atom", Some(token), &json!({ "symbol": "C" })).expect("first atom").0, 200);
    assert_eq!(http_post_json(port, "/api/edit/add_atom", Some(token), &json!({ "symbol": "C" })).expect("second atom").0, 200);
    let (status, body) = http_post_json(port, "/api/edit/add_bond", Some(token), &json!({ "a": 0, "b": 1, "order": 1 })).expect("valid bond");
    assert_eq!(status, 200, "valid bond failed: {body}");
    assert_eq!(http_post_json(port, "/api/edit/undo", Some(token), &json!({})).expect("bond undo").0, 200);
    assert_eq!(http_post_json(port, "/api/edit/redo", Some(token), &json!({})).expect("bond redo").0, 200);
}

#[test]
fn http_edit_group_c_fails_closed_and_preserves_undo_redo_integrity() {
    let token = "test-token-http-edit-group-c-sprint47";
    let (port, _server) = spawn_authenticated_http_server(token);
    for path in ["/api/edit/set_charge_spin", "/api/edit/set_atom_charge", "/api/edit/delete_atoms", "/api/edit/duplicate_selection", "/api/edit/annotation", "/api/edit/undo", "/api/edit/redo"] {
        let (status, _) = http_post_json(port, path, None, &json!({})).expect("group C auth response");
        assert_eq!(status, 401, "unauthenticated edit must fail at {path}");
    }
    let (status, _) = http_post_raw(port, "/api/edit/set_charge_spin", Some(token), b"{bad json").expect("malformed spin response");
    assert_eq!(status, 400);
    for body in [json!({ "multiplicity": 0 }), json!({ "multiplicity": 99 }), json!({ "charge": 9999 }), json!({ "charge": "bad" })] {
        let (status, _) = http_post_json(port, "/api/edit/set_charge_spin", Some(token), &body).expect("invalid spin response");
        assert_eq!(status, 400, "invalid charge/spin must fail closed: {body}");
    }
    for (path, body) in [
        ("/api/edit/set_atom_charge", json!({ "atom_id": 99, "charge": 1 })),
        ("/api/edit/delete_atoms", json!({ "atom_ids": [99] })),
        ("/api/edit/duplicate_selection", json!({ "atom_ids": [99] })),
        ("/api/edit/annotation", json!({ "action": "add", "annotation": {} })),
    ] {
        let (status, _) = http_post_json(port, path, Some(token), &body).expect("invalid group C response");
        assert_eq!(status, 400, "invalid group C request must fail closed at {path}");
    }
    assert_eq!(http_post_json(port, "/api/edit/set_charge_spin", Some(token), &json!({ "charge": 1, "multiplicity": 2 })).expect("valid spin").0, 200);
    assert_eq!(http_post_json(port, "/api/edit/undo", Some(token), &json!({})).expect("spin undo").0, 200);
    assert_eq!(http_post_json(port, "/api/edit/redo", Some(token), &json!({})).expect("spin redo").0, 200);
}

#[test]
fn http_workspace_group_a_jobs_and_engine_diagnostics_are_fail_closed() {
    let token = "test-token-http-workspace-group-a-sprint48";
    let (port, _guard) = spawn_authenticated_http_server(token);
    for path in [
        "/api/jobs",
        "/api/jobs/submit",
        "/api/jobs/cancel",
        "/api/engines/status",
        "/api/engines/diagnose",
    ] {
        let result = if path == "/api/jobs" || path.ends_with("/status") || path.ends_with("/diagnose") {
            http_get_with_status(port, path, None)
        } else {
            http_post_json(port, path, None, &json!({}))
        };
        assert_eq!(result.expect("unauthenticated group A response").0, 401, "{path}");
    }
    for path in ["/api/jobs/submit", "/api/jobs/cancel"] {
        assert_eq!(
            http_post_raw(port, path, Some(token), b"{bad-json")
                .expect("malformed group A response")
                .0,
            400,
            "{path}"
        );
    }
    for body in [json!({}), json!({ "kind": "" }), json!({ "kind": "not-a-job" }), json!({ "kind": "analysis", "params": { "input_file": "../escape.log" } })] {
        let status = http_post_json(port, "/api/jobs/submit", Some(token), &body)
            .expect("invalid job submit response")
            .0;
        assert!((400..500).contains(&status), "invalid job submit returned {status}: {body}");
    }
    for body in [json!({}), json!({ "job_id": "" }), json!({ "job_id": "../escape" }), json!({ "job_id": "job-999999" })] {
        let status = http_post_json(port, "/api/jobs/cancel", Some(token), &body)
            .expect("invalid job cancel response")
            .0;
        assert!((400..500).contains(&status), "invalid job cancel returned {status}: {body}");
    }
    for path in ["/api/jobs", "/api/engines/status", "/api/engines/diagnose"] {
        let (status, body) = http_get_with_status(port, path, Some(token)).expect("valid group A GET");
        assert_eq!(status, 200, "{path}: {body}");
    }
}

#[test]
fn http_workspace_group_b_hub_and_workflows_reject_unsafe_ids() {
    let token = "test-token-http-workspace-group-b-sprint48";
    let (port, _guard) = spawn_authenticated_http_server(token);
    let post_paths = [
        "/api/hub/favorite",
        "/api/hub/pin",
        "/api/hub/install",
        "/api/hub/uninstall_impact",
        "/api/workflows/run",
    ];
    for path in [
        "/api/hub/resources",
        "/api/hub/capabilities",
        "/api/workflows/catalog",
        "/api/workflows/runs",
    ] {
        assert_eq!(http_get_with_status(port, path, None).expect("unauthenticated group B GET").0, 401);
    }
    for path in post_paths {
        assert_eq!(http_post_json(port, path, None, &json!({})).expect("unauthenticated group B POST").0, 401);
        assert_eq!(http_post_raw(port, path, Some(token), b"{bad-json").expect("malformed group B POST").0, 400);
    }
    for path in ["/api/hub/favorite", "/api/hub/pin", "/api/hub/install", "/api/hub/uninstall_impact"] {
        for body in [json!({}), json!({ "id": "" }), json!({ "id": "unknown-sprint48-resource" }), json!({ "id": "../escape" })] {
            let status = http_post_json(port, path, Some(token), &body).expect("invalid hub ID response").0;
            assert!((400..500).contains(&status), "invalid hub ID returned {status}: {path} {body}");
        }
    }
    for body in [json!({}), json!({ "workflow_id": "" }), json!({ "workflow_id": "unknown-sprint48-workflow" }), json!({ "workflow_id": "../escape" })] {
        let status = http_post_json(port, "/api/workflows/run", Some(token), &body)
            .expect("invalid workflow ID response")
            .0;
        assert!((400..500).contains(&status), "invalid workflow ID returned {status}: {body}");
    }
    for path in ["/api/hub/resources", "/api/hub/capabilities", "/api/workflows/catalog", "/api/workflows/runs"] {
        let (status, body) = http_get_with_status(port, path, Some(token)).expect("valid group B GET");
        assert_eq!(status, 200, "{path}: {body}");
    }
}

#[test]
fn http_workspace_group_c_ai_plan_eval_and_doctor_are_fail_closed() {
    let token = "test-token-http-workspace-group-c-sprint48";
    let (port, _guard) = spawn_authenticated_http_server(token);
    for path in ["/api/ai/plan_workflow", "/api/ai/eval"] {
        assert_eq!(http_post_json(port, path, None, &json!({})).expect("unauthenticated group C POST").0, 401);
        assert_eq!(http_post_raw(port, path, Some(token), b"{bad-json").expect("malformed group C POST").0, 400);
    }
    assert_eq!(http_get_with_status(port, "/api/ai/doctor", None).expect("unauthenticated doctor").0, 401);
    for body in [json!({}), json!({ "query": "" }), json!({ "query": "../escape\0" })] {
        let status = http_post_json(port, "/api/ai/plan_workflow", Some(token), &body).expect("invalid plan response").0;
        assert!((400..500).contains(&status), "invalid plan returned {status}: {body}");
    }
    for body in [json!({}), json!({ "script": "" }), json!({ "script": "atom_count()", "max_operations": "bad" }), json!({ "script": "import_xyz(\"../escape.xyz\", \"bad\")" })] {
        let status = http_post_json(port, "/api/ai/eval", Some(token), &body).expect("invalid eval response").0;
        assert!((400..500).contains(&status), "invalid eval returned {status}: {body}");
    }
    let (status, body) = http_get_with_status(port, "/api/ai/doctor", Some(token)).expect("valid doctor response");
    assert_eq!(status, 200, "doctor: {body}");
    let (status, body) = http_post_json(port, "/api/ai/eval", Some(token), &json!({ "script": "atom_count()" })).expect("safe eval response");
    assert_eq!(status, 200, "eval: {body}");
    let (status, body) = http_post_json(port, "/api/ai/plan_workflow", Some(token), &json!({ "query": "frontier orbitals" })).expect("safe plan response");
    assert_eq!(status, 200, "plan: {body}");
}
