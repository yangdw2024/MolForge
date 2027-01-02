# Engineering Rules — MolForge Studio (Rust + Electron/React/WebGPU)

> All human and AI contributors MUST follow these rules. Core invariants are mechanically enforced by `scripts/ci/verify_architecture_gates.py` and `scripts/ci/sync_versions.py --check`.

## 1. Strict Pre-1.0 Versioning Policy (`[P2-STRICT-PRE-1-0-VERSION]`)
- **NEVER** bump any manifest (`molforge-core/Cargo.toml`, `desktop/package.json`, `npm/package.json`, `pypi/pyproject.toml`, `CITATION.cff`) to `v1.0` / `1.0.0` prematurely.
- All ongoing upgrades, refactors, and feature iterations MUST remain strictly in **`v0.x`** (`major == 0`). `v1.0.0` is reserved exclusively for the final milestone explicitly authorized by the maintainer.
- All distribution manifests must stay synchronized and pass `python scripts/ci/sync_versions.py --check`.

## 2. Unidirectional Architecture Boundaries
- **`molforge-core` (Domain & Scientific Kernel)**: Pure Rust, zero HTTP/UI/Electron/MCP transport imports. Single source of truth for molecular topology, coordinates, CDXML/XYZ/PDB/CIF I/O, 2D layout/declash, chemical linting, force-field fitting, and provenance contracts.
- **`molforge-server` (HTTP + MCP + Code Mode Shell)**: Thin transport and orchestration shell over `molforge-core`. Exposes REST/binary `MOLF` endpoints, dual-framing stdio MCP (`--mcp`) with deterministic Rhai sandbox (`molforge_eval`), and build/engine diagnostics (`--doctor`).
- **`desktop/` (Electron + React 19 + WebGPU)**: Visual presentation and command dispatch only; never silently alter scientific coordinates, units, or bond orders in rendering code.

## 3. Compiler & Zero-Panic Discipline
- Workspace lints enforce `warnings = "deny"` (`[workspace.lints.rust]`) plus Clippy `dbg_macro`, `todo`, and `unimplemented`.
- **Zero Production Panics (`[P2-ZERO-PROD-UNWRAP]`)**: Production code in `molforge-core/crates/*/src/` must not call `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, or `unimplemented!()`.
- **No Broad Lint Silencing (`[P2-NO-BROAD-ALLOW]`)**: Never add `#![allow(warnings)]` or `#![allow(clippy::all)]`.
- **NaN-Safe Ordering (`[P2-NO-NAN-UNSAFE-SORT]`)**: Never use `partial_cmp(...).unwrap_or(...)` for sorting floats; use `f64::total_cmp` (filtering non-finite values up front).

## 4. MCP & Code Mode Guardrails
- `stdio` MCP must accept both newline-delimited JSON-RPC 2.0 and `Content-Length` framing, enforce bounded input reads, negotiate protocol versions (`2024-11-05` / `2025-06-18` / `2025-11-25`), and enforce output byte budgets with actionable `how_to_fix` errors.
- Sandboxed `molforge_eval` scripts must always enforce hard operation fuel, expression depth, and string/array caps.

## 5. Repository Hygiene & Verification
- **Public Repo Hygiene (`[P2-PUBLIC-REPO-HYGIENE]`)**: Never commit hardcoded personal paths (e.g., `<drive>:\<workspace>`, `<drive>:\Users\...`, `/Users/...`, `/home/...`) in tracked source or scripts.
- Before pushing, run the `<2s` local gates (`verify_architecture_gates.py`, `sync_versions.py --check`) plus `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`.
