# MolForge Studio Validation & Security Report (`v0.10.2`)

> **Methodology**: Strictly distinguishes **internal unit/contract tests** from **live external-engine verification** and **security red-team probing**.  
> **Reference Standard**: [`ECOSYSTEM_DESIGN_AND_ENGINEERING_PLAYBOOK.md`](https://github.com/yangdw2024/WaveCraft)

---

## 1. Automated CI Matrix (Zero External Dependencies)

Executed on every push/PR to `master` (GitHub Actions Run [`51258513324`](https://github.com/yangdw2024/MolForge/actions/runs/51258513324)):

| Job | Runner | Scope | Result |
| --- | --- | --- | :---: |
| Rust Core Tests & Clippy | `ubuntu-latest` | `cargo test --workspace` + `cargo clippy --workspace --all-targets -- -D warnings` | PASS (26s) |
| Optional CalChem Feature Check | `ubuntu-latest` | `cargo check -p molforge-core --features calchem` | PASS (50s) |
| Desktop Typecheck, Lint & Unit Tests | `ubuntu-latest` | `tsc --noEmit`, `eslint` (0 errors), `vitest` (5 files / 15 tests including API parity across `routes/*.rs`) | PASS (25s) |
| Cross-Platform Cold-Start Smoke | `ubuntu-latest` | Production desktop bundle + `scripts/verify_acceptance.py` | PASS (1m23s) |
| Cross-Platform Cold-Start Smoke | `windows-latest` | Production desktop bundle + `scripts/verify_acceptance.py` | PASS (2m37s) |
| Package Validation | `ubuntu-latest` | `python -m build && twine check` + `npm pack --dry-run` | PASS (14s) |

---

## 2. Scientific, Encoding & Engine-Contract Tests

Located in `molforge-core/crates/molforge-core/tests/playbook_contracts.rs` and `chemistry_regression.rs`:

| Test Suite | Verified Invariant | Status |
| --- | --- | :---: |
| `test_decode_text_bytes_utf16_utf8_gbk` | Exact decoding of `UTF-16LE BOM`, `UTF-16BE BOM`, `UTF-8 BOM`, `UTF-8`, and real `GBK` bytes (`0xD6 0xD0 0xCE 0xC4` → `"中文"`) | PASS |
| `test_probe_fchk_header_early_stop_and_size_guard` | Early-stop 128 KiB header probe on >200 KB synthetic `.fchk` extracts title, `natoms=24`, `nbasis=106`, `charge=0`, `mult=1`; size guard rejects oversize full reads | PASS |
| `test_multiwfn_version_gate_38_vs_2026` | Detects `Version 3.8(dev)` vs `Multiwfn 2026.12.11`; blocks `7->27 HLY` on `3.8` to prevent silent `7->1 Hirshfeld` misrouting | PASS |
| `chemistry_regression.rs` | 6-format I/O round-trip matrix & aromaticity perception across OPV and heterocycles | PASS |

---

## 3. Fail-Closed Local HTTP Security Red-Team Verification

Tested live against release `molforge-server.exe` (`v0.10.2`):

| Probe | Expected | Actual |
| --- | :---: | :---: |
| `GET /api/health` (valid `Host`, no `Origin`) | `200`, `Cache-Control: no-store`, no `ACAO: *` | PASS |
| `GET /api/health` with `Host: evil.example:<port>` | `403 Forbidden` | PASS |
| `GET /api/health` with `Origin: null` (`file://`) | `403 Forbidden` | PASS |
| `POST /api/build/preset` without Bearer token | `401 Unauthorized` | PASS |
| `POST /api/build/preset` with malformed JSON `{bad` | `400 Bad Request` | PASS |
| `POST /api/open` / `save_mforge` / `align_batch` with `..` or system dir | `400 Bad Request` | PASS |
| `POST /api/qc/parse_log` targeting `C:\Windows\win.ini` | `400 Bad Request` | PASS |
| `POST /api/engines/configure` pointing into `MOLFORGE_DATA_DIR` (incl. `\\` double-sep bypass) | `400 Bad Request` | PASS |
| `POST /api/engines/configure` with non-allowlisted basename | `400 Bad Request` | PASS |
| `POST /api/preferences` with `http://127.0.0.1:...` `ai_base_url` | `400 Bad Request` | PASS |
| `GET /api/preferences` default `ai_model` & `ai_base_url` | `""` (zero hardcoded defaults) | PASS |

---

## 4. Full-Feature Headless E2E Visual Verification (`1280×720` & `1920×1080`)

Executed via headless Edge Playwright against compiled `desktop/dist` + live release `molforge-server.exe`:
- **Zero errors**: `console=0`, `page=0`, `http>=400=0`, `overflow=0` across all 8 views.
- **Verified interactive flows**:
  1. Overview (default `obsidian`: neutral charcoal `#0F1115` + cobalt blue `#3B82F6`)
  2. Molecule Library preset grid
  3. 2D/3D Split Editor + `50:50` split ratio preset + `Licorice (0.16 Å)` mode + offline `HTML` button
  4. Analysis Center collapsible engine status bar + live `Tight-Binding` (`CORE-01`) returning white ACS chart (`#ffffff` decoupled from dark UI) + live `MD-RDF` curve
  5. Jobs Center submitting and executing a real background `Tight-Binding` job
  6. Hub & Reports views
  7. Settings `3×3` balanced 9-theme grid (`obsidian` / `emerald` / `arctic` verified) + `13px` default font size
- **Walkthrough assets**: `docs/assets/molforge_demo_workflow.gif` and `docs/assets/screenshot_*.png`.

---

## 5. Honest Limitations & Untested Blind Spots

1. **Multiwfn `2026.12.11` live binary**: Version-banner gating is verified by unit tests against real banner snippets; full live execution on this workstation was verified with Multiwfn `3.8`, not `2026.12.11`.
2. **macOS native runtime**: Automated CI covers `ubuntu-latest` and `windows-latest`; prebuilt macOS installers/runtime smoke tests are not yet included in CI.
3. **Large-system (>100k atom) GB-scale `.fchk` streaming**: `probe_fchk_header` is verified on >200 KB synthetic `.fchk` files; full multi-GB `.fchk` stress benchmarks are not run in CI.
4. **External quantum chemistry accuracy**: MolForge orchestrates external binaries (`ORCA`, `Gaussian`, `xTB`, `Multiwfn`) and does not claim parity with full ab-initio solvers for its built-in Hückel tight-binding estimator (`CORE-01`).
