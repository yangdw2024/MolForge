//! `molforge-server` library crate.
//!
//! Exposes the pure-Rust HTTP/CLI/MCP/Code Mode implementation as a testable
//! public API. The binary entry point (`src/main.rs`) is a thin shell over this
//! library so that the Rhai host-function catalogue, the sandboxed evaluator
//! and the MCP wire protocol can all be exercised directly by integration tests.

pub mod build_info {
    include!(concat!(env!("OUT_DIR"), "/build_info.rs"));
}

#[macro_use]
pub mod state;
pub mod cli;
pub mod eval_vm;
pub mod mcp;
pub mod routes;
pub mod security;

/// Build the full `--doctor` / `GET /api/ai/doctor` payload: build fingerprint,
/// MCP capabilities, the 35-function Rhai Code Mode catalogue, and local engine
/// probes. The `code_mode_catalog` field is the serialized single source of
/// truth from [`eval_vm::host_api_catalog`].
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
                "host_function_count": eval_vm::host_api_catalog().len(),
                "host_functions": eval_vm::host_function_names()
            }
        },
        "engines": engines,
        "code_mode_catalog": eval_vm::host_api_catalog()
    })
}
