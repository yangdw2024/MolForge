# MolForge Studio — v0.14.0 Acceptance Criteria (Definition of Done)

Every release of MolForge Studio must satisfy all criteria below before tagging or publishing:

## 1. Rust Core & Native MCP Server
- [x] Zero stale `CalChem v0.3.0` optional git dependencies in `molforge-core/crates/molforge-core/Cargo.toml` (zero Cargo duplicate-package warnings).
- [x] `cargo test --workspace` passes 100% (including GAFF2 heterocycle bond/angle lookup tests, $sp^2$ improper dihedral tests, RB dihedral fitter tests, external `.itp` security tests, and MCP JSON-RPC unit tests).
- [x] `cargo clippy --workspace --all-targets -- -D warnings` passes with 0 warnings.
- [x] `molforge-server --version` matches the workspace version (`0.14.0`).
- [x] `molforge-server --mcp` passes live stdio JSON-RPC 2.0 smoke test (`initialize`, `tools/list` returning 8 tools, and `tools/call` on `molforge_health` and `molforge_fit_dihedral_rb`).

## 2. Physics & Force-Field Quality
- [x] `opv_forcefield.rs` emits GAFF2-typed bonds, angles, `[ pairs ]` (1-4), `[ dihedrals ]` (funct 3 RB with QC PES overrides), and `[ dihedrals ]` impropers (`funct 4`, $sp^2$ planarity) with `impropers_count` recorded in `bundle.json`.
- [x] `examples/opv_pm6_y6_demo/run_demo.py --thin-film-3dc --hpc slurm` runs end-to-end on a genuine **PM6:Y6** binary donor:acceptor 3D blend box with `verify_provenance.py` returning exit code `0` (`SHA-256 verified`).
- [x] Exported `dynamol.run_bundle.v1` executes cleanly on `dynamol run-bundle <bundle_dir> --device cpu --max-stage-steps 10` with exit code `0`.

## 3. Desktop UI, Packaging & Distribution
- [x] `desktop/`: `npm run typecheck`, `npm run lint`, `npm test`, and `npm run build` all pass cleanly.
- [x] `npm` (`@yangdw2024/molforge`) and `pypi` (`molforge-studio`) CLI wrappers support `--server`, `--mcp`, and `--download` with fail-closed `SHA256SUMS.txt` verification and local caching.
- [x] `.github/workflows/release.yml` builds and smoke-tests `molforge-server` (`windows-x64`, `linux-x64`, `macos-arm64`) plus `build-desktop` (`windows-x64` NSIS + portable `.exe`), publishes `SHA256SUMS.txt`, and publishes npm + PyPI.

## 4. Scientific Documentation & Engineering Hygiene
- [x] JOSS-ready methods manuscript present at `paper/paper.md` + `paper/paper.bib`.
- [x] All 7 version manifests (`molforge-core/Cargo.toml`, `desktop/package.json`, `npm/package.json`, `npm/index.js`, `pypi/pyproject.toml`, `pypi/molforge_studio_cli/cli.py`, `CITATION.cff`) are synchronized to `0.14.0`.
- [x] `repo_redlines_audit.py . --strict` passes with `ERRORS=0 | WARNS=0`.
