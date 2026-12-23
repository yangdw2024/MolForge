# Changelog

All notable changes to **MolForge** are documented in this file.

## [v0.10.3] - 2026-12-23

### Security
- **Enforced engine executable allowlist in `POST /api/preferences`** (`routes/workspace.rs`): all `*_path` engine overrides (`multiwfn_path`, `xtb_path`, `orca_path`, `gaussian_path`, `g16_path`, `gromacs_path`, `gmx_path`, `vmd_path`, `openbabel_path`, `obabel_path`, `calchem_path`, `rest_path`, `python_path`) are now validated via `sanitize_engine_override`, blocking arbitrary executables such as `cmd.exe` with HTTP `400`.
- Verified **16/16 PASS** on live red-team security suite (`qa_molforge_v0102_redteam.py`).

### Added
- **Fully Adjustable Panels & Floating Windows (WaveCraft-Aligned)**:
  - `AnalysisView`: resizable (`200–540px`, persisted in `localStorage`) and collapsible left catalog sidebar with double-click reset to `300px`.
  - `FloatingWindow`: Maximize/Restore button and left-edge resize handle alongside existing drag, edge/corner resize, minimize, double-click reset, and bounds persistence.
  - `InspectorPanel`: double-click divider reset to `320px`.
- Removed legacy tracked AI prompt doc (`docs/CHATGPT_3D渲染架构咨询_提示词.md`).
- Fixed stale `routes/qc_md.rs` references in `README.md` to `routes/analysis.rs`.

## [v0.10.2] - 2026-12-22

### Added
- **WaveCraft-Aligned Engineering & UI/UX Upgrade**:
  - 9 runtime CSS-variable themes centered on pure cool-neutral charcoal (`#0F1115 / #15181E / #1B1F27 / #232833`) with cobalt blue (`#3B82F6`) default accents (`obsidian` default, `arctic` light mode, 3×3 Settings grid).
  - Windows ClearType crisp typography (`-webkit-font-smoothing: auto`), `12–26px` global font scaling (default `13px`), and scientific font presets.
  - Persistent `FloatingWindow` cards and resizable split panes for 2D/3D workbench flexibility.
  - `Licorice (0.16 Å)` 3D display mode, 2-Pass isosurface depth pre-write, and zero-external-link strict-CSP offline 3D HTML export.
  - Publication-grade ACS/Nature white-background 2D charts decoupled from dark UI themes.
- **Complete Software Manual & Governance Suite**:
  - Added `README_ZH.md`, `docs/TUTORIAL.md`, `docs/VALIDATION.md`, `docs/THIRD_PARTY_ATTRIBUTION.md`, and silent Windows launcher `start_molforge_silent.vbs`.
  - Captured and embedded fresh `v0.10.2` full-feature E2E screenshots and workflow GIF (`docs/assets/`).

### Changed
- **Modularized `molforge-server`**: Split monolithic `main.rs` into maintainable route modules under `molforge-core/crates/molforge-server/src/routes/`.
- **Encoding & Engine Contract Hardening**: Added GBK/UTF-16/128 KiB `.fchk` probe and Multiwfn `3.8` vs `2026.x` compatibility gate.

### Fixed
- Fixed `localStorage` font-size parsing where `Number(null) === 0` clamped the default font size to `12px` instead of `13px`.
- Removed greenish/brownish tint from dark themes by switching to pure cool-neutral charcoal palettes.

## [v0.10.1]

- Fixed QA audit findings (P1-1 through P3-1): unified release chain across GitHub/PyPI/npm, fail-closed local HTTP security (`Host` / `Origin` / Bearer token / path traversal protection), and strict JSON error handling.

## [v0.10.0]

- Initial / latest documented release of **MolForge**: Lightweight AI-assisted molecular workbench for 2D/3D structure prep, inspection & local QC/MD engine orchestration (Electron + WebGPU + Rust)
- Deployed interactive project portal at https://yangdw2024.github.io/MolForge/
- Standardized CI verification, redlines audit compliance, and OSS governance files.
