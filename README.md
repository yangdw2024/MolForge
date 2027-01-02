# MolForge Studio

**Lightweight AI-assisted Molecular Workbench for 2D/3D Structure Prep, Inspection & Local Engine Orchestration (Electron + WebGPU + Rust).**

[![License](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](./LICENSE)
[![Release](https://img.shields.io/github/v/release/yangdw2024/MolForge)](https://github.com/yangdw2024/MolForge/releases)
[![PyPI](https://img.shields.io/pypi/v/molforge-studio)](https://pypi.org/project/molforge-studio/)
[![npm](https://img.shields.io/npm/v/@yangdw2024/molforge)](https://www.npmjs.com/package/@yangdw2024/molforge)
[![DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.24931903.svg)](https://doi.org/10.5281/zenodo.24931903)
[![CI](https://img.shields.io/github/actions/workflow/status/yangdw2024/MolForge/ci.yml?branch=master&style=flat-square&logo=githubactions&logoColor=white&label=CI)](https://github.com/yangdw2024/MolForge/actions/workflows/ci.yml) [![Website](https://img.shields.io/badge/Website-Live_Portal-2563eb?style=flat-square&logo=githubpages&logoColor=white)](https://yangdw2024.github.io/MolForge/) [![Platform](https://img.shields.io/badge/platform-Windows_%7C_macOS_%7C_Linux-475569?style=flat-square)](https://yangdw2024.github.io/MolForge/) [![MCP](https://img.shields.io/badge/MCP-Compatible-10b981?style=flat-square)](glama.json)

[English](./README.md) · [简体中文](./README_ZH.md) · [Software Manual (说明书)](./docs/TUTORIAL.md) · [Validation Report](./docs/VALIDATION.md) · [Third-Party Attribution](./docs/THIRD_PARTY_ATTRIBUTION.md) · [Changelog](./CHANGELOG.md)

MolForge Studio (`v0.45.0`) is a lightweight desktop workbench focused on the practical front-half and ecosystem orchestration of computational chemistry & organic photovoltaics (OPV): drawing 2D molecules (`OscBold` ChemDraw-parity `.cdxml` with live `(E)/(Z)` badges), inspecting synchronized 3D geometries via WebGPU (with physically-correct `.cub` isosurface normals on anisotropic/skewed grids and adaptive `128³`+ stride HUD telemetry), batch-ingesting `osc-papers-daily` `opv.molecule.v1` JSONL libraries, constructing 3D $\pi$-$\pi$ dimers & multi-component evaporation slabs (`CF`/`CB`/`o-XY`/`CN`/`DIO` + `3dc`), running QC-coupled force-field parameterization (`opv.qc_couplings.v1`, 6-term RB dihedral fitting, `.itp` charge/dihedral refinement, external Sobtop/OpenFF `.itp` import, live `CalChem` CLI), exposing 18 native dual-framing stdio MCP tools (including pure-Rust Rhai Code Mode `molforge_eval` and `molforge_doctor`), exporting zero-drive-path `dynamol.run_bundle.v1` + HPC Slurm/PBS/LSF packages, and handing off cleanly to `DynaMol`, `GROMACS-Studio`, `WaveCraft`, and `MolNova`.

> **Versioning Note:** Starting with `0.9.0`, all crates (`molforge-core`, `molforge-server`), desktop builds, and CLI wrappers follow unified pre-1.0 SemVer. Earlier experimental tags (`v7.4.3`, `v8.1.0`, `v8.2.0`) remain archived in Git history.

---

## 15-Second Workflow Demo

![MolForge Studio 15-Second AI-Native Workflow Walkthrough](./docs/assets/molforge_demo_workflow.gif)

*End-to-end closed loop: 2D/3D structure prep → 118-element builder → WebGPU 3D inspection → Tight-Binding / Multiwfn analysis → local engine orchestration → verifiable `molforge.provenance.v1` bundle export.*

## Screenshots

| 2D Chemical Sketcher + Synchronized WebGPU 3D Viewport | Analysis Workbench (Multiwfn NCI/RDG & Frontier MO Ladder) |
| :---: | :---: |
| ![2D Sketcher and WebGPU 3D Viewport](./docs/assets/screenshot_editor_2d_3d.png) | ![Analysis Workbench with Real Multiwfn Run](./docs/assets/screenshot_analysis_workbench.png) |
| *Live 2D-to-3D split editor showing aspirin (`desktop/src/views/EditorView.tsx`, `Viewport3D.tsx`, `Molecule2DCanvas.tsx`).* | *Local Multiwfn 3.8 promolecular NCI/RDG run (`134,862` grid points) and tight-binding orbital ladder (`desktop/src/views/AnalysisView.tsx`).* |

---

## How MolForge Relates to My Other Chem Projects

To avoid feature overlap across repositories, each project in this ecosystem has a distinct scope:

| Repository | Scope & Positioning | When to Use It Instead of / Alongside MolForge |
| --- | --- | --- |
| [**MolForge**](https://github.com/yangdw2024/MolForge) *(this repo)* | **Lightweight molecular prep workbench & local orchestrator** (Electron 35 + WebGPU + Rust HTTP core) | Quick 2D/3D sketching, geometry inspection, SMILES/MOL/PDB/XYZ/GJF/CIF I/O, input-file prep, and launching local CLI tools. |
| [**CalChem**](https://github.com/yangdw2024/CalChem) | **Standalone native Rust/CUDA quantum chemistry solver** (`HF/DFT`, gradients, couplings, `.fchk`) | Standalone SCF/DFT calculation CLI/library. MolForge integrates live `calchem_cli` (`v0.8.0+`/`v0.9.0`) via `CALCHEM_BIN`/`PATH` for `opv.qc_couplings.v1` and WaveCraft `.fchk` handoff. |
| [**DynaMol**](https://github.com/yangdw2024/DynaMol) | **GPU-accelerated Rust/CUDA MD engine** (`dynamol.run_bundle.v1`, OPV `thin_film_3dc`, PME) | Production GPU MD simulation directly consuming MolForge's `dynamol.run_bundle.v1` bundles. |
| [**GROMACS-Studio**](https://github.com/yangdw2024/GROMACS-Studio) | **Full-lifecycle GROMACS MD workbench & daemon** (`v0.4.1`, trajectory/RDF/MSD/free energy) | End-to-end GROMACS MD workflow management and post-processing (`gmx-studio-daemon` natively imports `dynamol.run_bundle.v1`). |
| [**MolNova**](https://github.com/yangdw2024/MolNova) | **Pure native Rust GPU molecular & volumetric desktop viewer** (`wgpu` + `egui` + WGSL, zero Python/Electron) | High-FPS native rendering of large trajectories (320k–100M streaming `.mnov`) and volumetric scalar fields. |
| [**WaveCraft**](https://github.com/yangdw2024/WaveCraft) | **High-performance 3D wavefunction & isosurface renderer** (Rust + React 19 / Three.js WebGL for Multiwfn 3.8) | Deep 3D volumetric orbital, ESP surface, and NCI isosurface visualization. |
| [**GROMACS-GUI**](https://github.com/yangdw2024/GROMACS-GUI) | **Full-lifecycle PyQt5 GROMACS MD toolkit** (system setup, EM, NVT/NPT, production, solvent evaporation, free energy, trajectory analysis) | End-to-end molecular dynamics simulations and full MD post-processing. MolForge only generates 5 starter `.mdp`/script files and quick pairwise RDF. |
| [**gaussian-dsh-plugin**](https://github.com/yangdw2024/gaussian-dsh-plugin) | **Dedicated Gaussian DSH plugin/helper** | Specialized Gaussian scripting and job workflows. |

---

## Implemented & Verified Features (Mapped to Source)

Every feature listed below is implemented in this repository and can be traced directly to its source files:

### Desktop Workbench (`desktop/`)
- **2D Chemical Sketcher & Periodic Table**: Atom/bond drawing, 118-element periodic table modal, right-click atom element/charge & bond-order context menus (`desktop/src/components/editor/Molecule2DCanvas.tsx`, `ChemicalToolRail.tsx`, `PeriodicTableModal.tsx`, `CanvasContextMenu.tsx`).
- **WebGPU 3D Viewport & Geometry Inspection**: Synchronized 3D rendering (`Ball & Stick`, `CPK`, `Stick`, `Wireframe`), orthographic/projection camera views (`Front`, `Top`, `Side`), and 2/3/4-atom distance, angle, and dihedral measurement (`desktop/src/components/editor/Viewport3D.tsx`, `desktop/src/views/EditorView.tsx`).
- **Floating HUD Utilities**: Fragment grafting library, Cartesian coordinates table, calculation input setup dialog, tight-binding orbital energy ladder SVG export, and an optional AI Copilot sidebar (requires user-provided API key; explicitly degrades to an offline mode notice when unconfigured) (`desktop/src/components/layers/FragmentsLayer.tsx`, `CoordinatesTableModal.tsx`, `CalculationSetupModal.tsx`, `OrbitalLadderModal.tsx`, `AiCopilotLayer.tsx`).

### Rust Core & Local Engine Adapters (`molforge-core/`)
- **Molecular Model, Undo Stack & Multi-Format I/O**: Pure-Rust molecule representation, undoable command dispatch, presets, binary scene framing, and parsers/writers for SMILES/JSON, `.xyz`, `.mol`/`.sdf`, `.pdb`, `.gjf`, and `.cif` (`molforge-core/crates/molforge-core/src/{model.rs,commands.rs,io.rs,presets.rs,binary.rs}`).
- **Built-in Lightweight Analyses**:
  - Tight-binding π-MO frontier orbital estimator (`CORE-01`) & heavy-atom least-squares plane planarity (`PROP-MPP` / MPP & SDP) (`molforge-core/crates/molforge-core/src/summary.rs`).
  - Pairwise Radial Distribution Function (`MD-RDF`) (`molforge-core/crates/molforge-core/src/engines.rs`).
  - 4-point organic semiconductor reorganization energy endpoint (`/api/qc/reorganization_energy`) (`molforge-core/crates/molforge-server/src/routes/analysis.rs`).
- **Optional CalChem Integration**: Supports runtime `calchem_cli` integration via `CALCHEM_BIN`/`PATH`, plus optional compile-time `--features calchem` (`molforge-core/crates/molforge-core/src/qc.rs`) for `HF/RHF/UHF/RKS/UKS`, `B3LYP`, `B3LYP5`, `PBE`, `PBE0`, `BLYP`, `LDA/SVWN5`, `CAM-B3LYP`, `wB97X`, `wB97X-D`, and dipole magnitudes.
- **External CLI Wrappers** *(require user-installed local binaries)*:
  - **Multiwfn 3.8**: `WFN-12` (promolecular or wavefunction NCI/RDG) plus `WFN-01` (ESP), `WFN-06` (Mayer bond order), and `WFN-08` (ADCH charges; strictly requires a real `.fchk`/`.fch`/`.wfn`/`.wfx`/`.molden` wavefunction file) (`molforge-core/crates/molforge-core/src/engines.rs`).
  - **Gaussian / ORCA / REST / GFN2-xTB**: Input generation and local subprocess execution (`molforge-core/crates/molforge-core/src/engines.rs`).
  - **GROMACS Starter Templates**: Generates starter `minim.mdp`, `nvt.mdp`, `npt.mdp`, `md.mdp`, and `run_gmx.sh` via `/api/md/generate_gromacs` (`molforge-core/crates/molforge-server/src/routes/analysis.rs`).
- **Local Job Queue & Workflow Provenance**: Sequential/background task tracking and reproducible workflow runs (`molforge-core/crates/molforge-core/src/{jobs.rs,workflow.rs,hub.rs}`, `desktop/src/views/{JobsView.tsx,HubView.tsx,AnalysisView.tsx}`).

> **Legacy v7.4.3 Branch**: The earlier PyQt6 implementation is preserved on branch [`legacy-v7`](https://github.com/yangdw2024/MolForge/tree/legacy-v7) and tag `v7.4.3`. The current `v0.x` line is a clean-room rebuild on a pure-Rust core + Electron/React desktop.

---

## Non-Goals & Roadmap

- **Explicit Non-Goals**: MolForge does **not** aim to replace full commercial ChemDraw suites, dedicated 3D volumetric/isosurface suites (use [WaveCraft](https://github.com/yangdw2024/WaveCraft)), full production MD GUIs (use [GROMACS-GUI](https://github.com/yangdw2024/GROMACS-GUI)), or standalone quantum chemistry solvers (use [CalChem](https://github.com/yangdw2024/CalChem)).
- **Planned / Roadmap**:
  - Expanding real-world dirty-data regression corpora (`.cif`, `.pdb`, `.cdxml`, Gaussian/ORCA logs).
  - Decoupling the optional `--features calchem` dependency from a local sibling path to a published crate / Git revision for turnkey CI builds.
  - Richer interactive chart inspectors for UV-Vis / TD-DFT and MD trajectory diagnostics.

---

## Quick Start

### One-Line AI MCP Setup (Claude Code / Cursor / Codex / Antigravity / DeepSeek)

```text
https://github.com/yangdw2024/MolForge Download or install MolForge Studio, configure `molforge-server --mcp` as an MCP Server for this AI tool, then run `molforge-server --doctor` and `molforge_eval` to verify it works and show me how to use it.
```

- **Cross-Platform Desktop & Server Binaries (`v0.45.0`)**: Download Windows (`setup.exe` / `portable.exe`), Linux (`AppImage` / server tarball), or macOS (`arm64 DMG` / server tarball) with `SHA256SUMS.txt` from [GitHub Releases](https://github.com/yangdw2024/MolForge/releases/tag/v0.45.0).
- **PyPI Launcher (`molforge-studio`)**:
  ```bash
  pip install -U molforge-studio
  molforge --status
  ```
- **npm CLI Wrapper (`@yangdw2024/molforge`)**:
  ```bash
  npx @yangdw2024/molforge --status
  npx @yangdw2024/molforge --server
  ```

### Local Development

```powershell
# 1. Rust core HTTP server (add `--features calchem` when sibling CalChem workspace is present)
cd molforge-core
cargo test
cargo build --release

# 2. Desktop frontend & Electron workstation
cd ../desktop
npm install
npm run typecheck
npm run lint
npm test
npm run pack:win
```

---

## 中文简介

**MolForge Studio (`v0.45.0`)** 是一款轻量级分子结构准备、三维检查与本地计算引擎调度工作台（**Electron 35 + React 19 + WebGPU + 纯 Rust 内核**）。

- **明确边界**：MolForge 聚焦于「2D 草绘 / 3D 构型检查 / 格式转换 / 输入文件生成与本地 CLI 工具调度」；若需要原生 Rust/CUDA 量子化学求解引擎请使用 [CalChem](https://github.com/yangdw2024/CalChem)，需要高性能三维波函数/等值面渲染请使用 [WaveCraft](https://github.com/yangdw2024/WaveCraft)，需要完整 GROMACS 动力学全流程请使用 [GROMACS-GUI](https://github.com/yangdw2024/GROMACS-GUI)。
- 原 PyQt6 `v7.4.3` 代码已完整归档于 `legacy-v7` 分支与 `v7.4.3` 标签；当前主线为 Electron + React + Rust 内核重建。

---

## License

Licensed under the [Apache License, Version 2.0](./LICENSE). Copyright 2026 MolForge Team (yangdw2024).

---

## Governance & Resources

- **Interactive Website**: [https://yangdw2024.github.io/MolForge/](https://yangdw2024.github.io/MolForge/)
- **Trust & Policies**: [Security Policy](SECURITY.md) · [Contributing](CONTRIBUTING.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Changelog](CHANGELOG.md)
