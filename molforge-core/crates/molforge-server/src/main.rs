//! MolForge Studio Native Rust HTTP + Binary `MOLF` Core Server.
//!
//! Runs standalone on `127.0.0.1:18765` (configurable via `MOLFORGE_PORT`)
//! with ZERO mandatory Python dependency.

#[macro_use]
mod state;
mod cli;
mod eval_vm;
mod mcp;
mod routes;
mod security;

pub mod build_info {
    include!(concat!(env!("OUT_DIR"), "/build_info.rs"));
}

use security::{
    constant_time_eq, cors_headers, generate_auth_token, header_value, is_allowed_host,
    validate_origin,
};
use state::{err_response, AppState, HttpResponse};
use std::sync::{Arc, Mutex};
use tiny_http::{Method, Request, Response, StatusCode};

pub fn doctor_report() -> serde_json::Value {
    let engines =
        molforge_core::engines::probe_all(&molforge_core::engines::EnginePaths::default(), None);
    serde_json::json!({
        "name": "molforge-studio",
        "version": env!("CARGO_PKG_VERSION"),
        "build": {
            "git_head": build_info::BUILD_GIT_HEAD,
            "target": build_info::BUILD_TARGET,
            "profile": build_info::BUILD_PROFILE,
            "rustc": build_info::BUILD_RUSTC
        },
        "mcp": {
            "protocols": ["2024-11-05", "2025-06-18", "2025-11-25"],
            "framing": ["newline-jsonrpc", "content-length"],
            "code_mode": {
                "tool": "molforge_eval",
                "engine": "rhai",
                "default_max_operations": eval_vm::DEFAULT_MAX_OPERATIONS,
                "hard_max_operations": eval_vm::HARD_MAX_OPERATIONS,
                "host_function_count": eval_vm::HOST_FUNCTIONS.len(),
                "host_functions": eval_vm::HOST_FUNCTIONS
            }
        },
        "engines": engines
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = cli::try_handle_cli(&args) {
        std::process::exit(code);
    }

    for arg in &args {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("molforge-server {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--doctor" => {
                let report = doctor_report();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).unwrap_or_else(|_| report.to_string())
                );
                return;
            }
            "--mcp" => {
                mcp::run_stdio_mcp();
                return;
            }
            "--help" | "-h" => {
                println!(
                    "molforge-server {} — MolForge Studio Native Rust HTTP, CLI & MCP Core Server\n\nFlags:\n  --mcp                            Run as a stdio JSON-RPC 2.0 MCP Server (dual-framing + 33-fn Rhai Code Mode)\n  --doctor                         Print build fingerprint, MCP capabilities, and local engine probes as JSON\n  --eval <script> [--input <file>] Execute a deterministic Rhai chemistry script headlessly and print JSON\n  --eval-file <path> [--input <f>] Execute a .rhai script file headlessly and print JSON\n  --inspect <file>                 Inspect any supported molecular file and print formula/MW/rings/validation JSON\n  --convert <in> <out>             Convert between .xyz, .mol, .sdf, .pdb, .mol2, .poscar, .cdxml, .gjf, .inp, .xtb, .mforge
  --bench [--iters <N>]            Run pure-Rust micro-benchmarks (preset, CDXML round-trip, lint, declash, Rhai VM) as JSON
  --screen <dir> [--out <f>]       Batch-screen a folder of molecules into a validated JSON or CSV report (optional --script)\n  -V, --version                    Print version and exit\n  -h, --help                       Show this help\n\nEnv:\n  MOLFORGE_HOST        Bind address (default: 127.0.0.1)\n  MOLFORGE_PORT        TCP port (default: 18765)\n  MOLFORGE_AUTH_TOKEN  Bearer token (auto-generated if unset)\n  MOLFORGE_MCP_RESULT_MB  Max single MCP result payload in MiB (default: 4, max: 16)\n  CALCHEM_BIN          Optional external calchem_cli executable path",
                    env!("CARGO_PKG_VERSION")
                );
                return;
            }
            _ => {}
        }
    }

    let host = std::env::var("MOLFORGE_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port: u16 = std::env::var("MOLFORGE_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(18765);
    let addr = format!("{host}:{port}");

    let (auth_token, generated) = match std::env::var("MOLFORGE_AUTH_TOKEN") {
        Ok(tok) if !tok.trim().is_empty() => (tok.trim().to_string(), false),
        _ => (generate_auth_token(), true),
    };

    let server = match tiny_http::Server::http(&addr) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("molforge-server failed to bind http://{addr}: {err}");
            std::process::exit(1);
        }
    };
    let state = Arc::new(Mutex::new(AppState::new(auth_token.clone(), port)));
    println!("molforge-server listening on http://{addr}");
    if generated {
        println!("molforge-server auth token: {auth_token}");
    }

    for mut req in server.incoming_requests() {
        let state = state.clone();
        std::thread::spawn(move || {
            let resp = handle_request(&mut req, &state);
            let _ = req.respond(resp);
        });
    }
}

fn handle_request(req: &mut Request, state: &Arc<Mutex<AppState>>) -> HttpResponse {
    let (bound_port, expected_token) = {
        let st = state.lock().unwrap_or_else(|e| e.into_inner());
        (st.bound_port, st.auth_token.clone())
    };

    if !is_allowed_host(header_value(req, "Host"), bound_port) {
        return err_response(403, "forbidden host");
    }

    let allowed_origin = match validate_origin(header_value(req, "Origin"), bound_port) {
        Ok(orig) => orig,
        Err(()) => return err_response(403, "forbidden origin"),
    };

    if *req.method() == Method::Options {
        let mut resp = Response::from_data(Vec::new()).with_status_code(StatusCode(204));
        for h in cors_headers(allowed_origin.as_deref()) {
            resp.add_header(h);
        }
        return resp;
    }

    let path = req.url().split('?').next().unwrap_or("/").to_string();
    if path != "/api/health" {
        let provided = header_value(req, "Authorization")
            .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
            .map(str::trim)
            .unwrap_or("");
        if !constant_time_eq(provided.as_bytes(), expected_token.as_bytes()) {
            let mut resp = err_response(401, "unauthorized");
            for h in cors_headers(allowed_origin.as_deref()) {
                resp.add_header(h);
            }
            return resp;
        }
    }

    let method = req.method().clone();
    let mut resp = handle_route(method, &path, req, state);
    for h in cors_headers(allowed_origin.as_deref()) {
        resp.add_header(h);
    }
    resp
}

fn handle_route(
    method: Method,
    path: &str,
    req: &mut Request,
    state: &Arc<Mutex<AppState>>,
) -> HttpResponse {
    if path.starts_with("/api/edit/") {
        return routes::edit::handle(method, path, req, state);
    }
    if path.starts_with("/api/analysis/")
        || path.starts_with("/api/qc/")
        || path.starts_with("/api/md/")
        || path.starts_with("/api/geometry/")
        || path.starts_with("/api/chemistry/")
        || path.starts_with("/api/scaffolds")
        || path.starts_with("/api/polymer/")
        || path.starts_with("/api/opv/")
        || path.starts_with("/api/export/")
        || path.starts_with("/api/sync/")
    {
        return routes::analysis::handle(method, path, req, state);
    }
    if path.starts_with("/api/engines/")
        || path.starts_with("/api/jobs")
        || path.starts_with("/api/preferences")
        || path.starts_with("/api/hub/")
        || path.starts_with("/api/skills/")
        || path.starts_with("/api/workflows/")
        || path.starts_with("/api/ai/")
        || path.starts_with("/api/delivery/")
        || path.starts_with("/api/provenance/")
    {
        return routes::workspace::handle(method, path, req, state);
    }
    routes::document::handle(method, path, req, state)
}
