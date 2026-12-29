---
title: 'MolForge Studio: A Rust-Native, Contract-Driven Molecular Workbench for Organic Photovoltaic Structure Preparation, Force-Field Parameterization, and AI-Agent Orchestration'
tags:
  - Rust
  - computational chemistry
  - organic photovoltaics
  - molecular dynamics
  - force field parameterization
  - Model Context Protocol
  - WebGPU
authors:
  - name: Dongwei Yang
    orcid: 0009-0006-6247-4924
    affiliation: 1
affiliations:
  - name: Independent Researcher
    index: 1
date: 28 December 2026
bibliography: paper.bib
---

# Summary

Organic photovoltaic (OPV) and organic semiconductor research routinely spans disconnected software islands: 2D chemical drawing (ChemDraw `.cdxml`), quantum-chemistry (QC) calculations (Gaussian, ORCA, CalChem, xTB), force-field parameterization (GAFF2, Sobtop, ACPYPE), classical molecular dynamics (GROMACS, DynaMol), and publication-grade 3D rendering. Manual file translation across these stages is error-prone, strips chemical provenance, and blocks reproducible high-throughput screening or autonomous AI-agent workflows.

**MolForge Studio** is an open-source, Apache-2.0 licensed molecular workbench built on a zero-Python-dependency native Rust core (`molforge-core` + `molforge-server`), an Electron + React + WebGPU desktop interface, and a native stdio Model Context Protocol (`--mcp`) server. It unifies ChemDraw-parity 2D/3D structure preparation, chemical-environment GAFF2 force-field generation with QC-fitted Ryckaert-Bellemans (RB) torsions and $sp^2$ planar impropers, periodic donor:acceptor blend-box construction, and cryptographically verified SHA-256 provenance bundles (`dynamol.run_bundle.v1`) across a modular scientific ecosystem.

# Statement of Need

Existing open-source molecular editors such as Avogadro 2 [@hanwell2012avogadro] and general cheminformatics toolkits such as RDKit [@rdkit] and Open Babel [@oboyle2011openbabel] provide strong standalone editing or scripting primitives, yet leave three recurring bottlenecks in OPV and conjugated-polymer workflows:

1. **Fragmented QC-to-MD parameter handoff**: Conjugated donor:acceptor systems (e.g., PM6:Y6 [@yuan2019single]) require accurate inter-ring dihedral barriers, aromatic/heterocyclic bond-angle stiffness, planar $sp^2$ improper restraints, and normalized RESP/CM5 partial charges. Ad-hoc scripts frequently drop `[ pairs ]`, omit $sp^2$ impropers, hardcode machine-local `#include` paths, or lose track of which QC method generated which topology.
2. **Lack of machine-verifiable cross-tool contracts**: Literature extraction, polymer repeat-unit standardization (`n=1` H-capped SMILES), thin-film `3dc` slab electrostatics, and HPC job submission rarely share versioned JSON schemas with end-to-end SHA-256 integrity verification.
3. **Absence of a native AI-agent control plane**: Modern LLM-driven research agents need deterministic, schema-validated local tools (via stdio JSON-RPC 2.0 MCP) rather than fragile GUI automation or untrusted shell scraping.

MolForge Studio addresses these gaps by pairing a fast native Rust chemistry kernel with four versioned JSON contracts (`opv.molecule.v1`, `opv.qc_couplings.v1`, `dynamol.run_bundle.v1`, and `molnova.scene.v1`) and exposing them identically over desktop WebGPU UI, local authenticated HTTP, and stdio MCP.

# Architecture and Key Features

MolForge Studio is structured into four decoupled layers:

- **Native Rust Core (`molforge-core`)**: Implements 2D/3D molecular graph modeling, lossless `.cdxml` roundtrip I/O with an `OscBold` publication preset, a 16-rule OSC 2D linter, dual-monomer GCD-simplified copolymer assembly, live 2D CIP `(R)/(S)` and acyclic `(E)/(Z)` stereochemistry perception with 600 DPI PNG / vector SVG export, SVD face-on $\pi$-$\pi$ dimer construction, collision-avoiding 3D periodic blend-box packing (`build_periodic_blend_box_3d`), multi-component thin-film evaporation slabs (`CF`, `CB`, `o-XY`, `CN`, `DIO` + configurable `3dc` vacuum gap), batch `opv.molecule.v1` JSONL ingestion, and chemical-environment GAFF2 typing [@wang2004gaff].
- **QC-Coupled Force-Field Engine (`opv_forcefield.rs` & `opv_batch.rs`)**: Emits self-contained GROMACS topologies (`system.gro`, `system.top`, `ff.itp`, `md.mdp`) featuring GAFF2-typed harmonic bond/angle lookup tables for OPV heterocycles (thiophene, benzothiadiazole, carbonyl, nitrile, halogenated aromatics), `[ pairs ]` (1-4 nonbonded interactions), periodic $sp^2$ `[ dihedrals ]` impropers (`funct 4`), and least-squares 6-term Ryckaert-Bellemans dihedral fitting (`funct 3`) [@ryckaert1978molecular] from relaxed QC potential energy surface scans. External `.itp` files from Sobtop, ACPYPE, or OpenFF can be imported, validated for charge neutrality and path safety (rejecting absolute `#include` paths), and patched in place via `apply_qc_refinement_to_itp` with integer-normalized RESP/CM5 charges, RB dihedral overrides, and SHA-256 digests.
- **Native HTTP & Stdio MCP Server (`molforge-server`)**: Provides a single compiled binary (`windows-x64`, `linux-x64`, `macos-arm64`) supporting both fail-closed localhost HTTP (`Host`/`Origin`/Bearer-token guarded) and `--mcp` stdio JSON-RPC 2.0 mode exposing 16 OPV/molecular tools (`molforge_health`, `molforge_build_preset`, `molforge_import_xyz`, `molforge_build_blend_box_3d`, `molforge_fit_dihedral_rb`, `molforge_export_opv_molecule`, `molforge_export_md_bundle`, `molforge_validate_itp`, `molforge_lint_2d`, `molforge_declash_2d`, `molforge_export_cdxml`, `molforge_import_cdxml`, `molforge_assemble_polymer_2d`, `molforge_run_calchem_couplings`, `molforge_build_molnova_scene`, and `molforge_handoff_ecosystem`). The Electron desktop shell dynamically negotiates free loopback ports (propagating the bound port into CSP and UI status surfaces), while the npm (`@yangdw2024/molforge`) and PyPI (`molforge-studio`) CLI wrappers automatically download, SHA-256 verify, and cache the matching `molforge-server` release binary on first run.
- **Reproducible Provenance & Ecosystem Handoff**: Every exported MD bundle generates relative-path GROMACS [@abraham2015gromacs] / DynaMol inputs, optional `thin_film_3dc` slab electrostatics with `energygrps`/`freezegrps`/`evap_z_nm` metadata, Slurm/PBS/LSF submission scripts, a `molnova.scene.v1` visualization manifest, `ecofig.style.v1` publication chart presets, and a standalone zero-dependency `verify_provenance.py` script that validates the SHA-256 hash chain recorded in `bundle.json`.

# Verification and Reproducible Benchmark

MolForge Studio includes an automated test suite spanning 56 Rust unit and integration tests (covering `.cdxml` roundtrip, stereocenter/aromaticity perception, 54-molecule valence parity, RB dihedral least-squares recovery to $7.42 \times 10^{-7}\ \text{kJ mol}^{-1}$ RMSE in the live MCP benchmark, GAFF2 heterocycle bond/angle lookup, $sp^2$ improper emission, external `.itp` security validation, multi-component evaporation slabs, batch ingestion, and 16-tool MCP JSON-RPC calls) alongside 20 Vitest frontend/security tests (including CIP `(R)/(S)` and `(E)/(Z)` stereochemistry guards, dynamic CSP port checks, and `ecofig.style.v1` round-trips) and a strict static engineering-redlines gatekeeper (`ERRORS=0, WARNS=0`).

Two self-contained benchmark scripts validate end-to-end reproducibility: `examples/opv_pm6_y6_demo/run_demo.py` exercises the binary PM6:Y6 donor:acceptor closed loop, and `examples/ecosystem_8repo_showcase/run_showcase.py` demonstrates the full `PM6:Y6:CF:DIO` evaporation-slab chain—batch-ingesting `opv.molecule.v1` JSONL records (`2 accepted`, `1 needs_review`), exporting `OscBold` `.cdxml`, packing an 11-molecule / 136-atom `3dc` slab ($40.42 \times 40.42 \times 70.42\ \text{\AA}$, `evap_z = 5.543 nm`), fitting a 25-point RB torsion potential ($1.98 \times 10^{-7}\ \text{kJ mol}^{-1}$ RMSE), emitting a 13-file `dynamol.run_bundle.v1` (`141` 1-4 pairs, `168` dihedrals, `21` $sp^2$ impropers) with `molnova.scene.v1` and dual-flavor `ecofig.style.v1`, and confirming SHA-256 integrity via `verify_provenance.py`. Cross-repository relay checks verified that the exported `PM6:Y6:CF:DIO` bundle passes both `GROMACS-Studio` (`gmx-mcp` `manage_dynamol_run_bundle`) and `DynaMol` (`inspect-bundle` plus 20-step CPU `f64` `run-bundle` with `slab_3dc` active, momentum drift $3.40 \times 10^{-14}\ \text{amu nm ps}^{-1}$), renders at 600 DPI in `MolNova` from `.gro`/bundle scenes, and injects live `CalChem` `B3LYP/6-31G(d,p)` RESP charges (`--task charges`) into thiophene `.itp` (`charges_patched=9`, net charge $-0.0\ e$).

To quantify accuracy and disclose limitations honestly (`docs/FORCEFIELD_BENCHMARK.md`), five core OPV conjugated fragments (thiophene, fluorobenzene, benzonitrile, 2-acetylthiophene, and 2,1,3-benzothiadiazole; 61 atoms, 62 bonds, 93 angles) plus three unseen held-out OPV fragments (2,2'-bithiophene, 2-methylthiophene, and 1,4-difluorobenzene; 41 bonds, 63 angles) were benchmarked against external **Sobtop 2026.1.16** (official AmberTools GAFF2 tables) and **CalChem** `B3LYP/6-31G(d,p)` RESP/CM5 charges. With graph-based 5-/6-membered ring perception (`cc`/`nc` vs. `ca`/`nb`) and aromatic hydrogen typing (`ha`/`h4`), built-in GAFF2 parameters achieve $\text{MAE} = 0.00003\ \text{nm}$ (max $0.00103\ \text{nm}$) for bond lengths, $0.53\%$ MAPE for bond force constants, and $\text{MAE} = 0.11^\circ$ (max $2.76^\circ$) for equilibrium angles on the unseen held-out fragments, with all 8/8 fragments passing `DynaMol` `inspect-bundle` and automated Ubuntu Linux CI executing real `gmx grompp -maxwarn 0` and steepest-descent `gmx mdrun`. However, default electronegativity heuristic partial charges deviate substantially from `B3LYP/6-31G(d,p)` RESP ($\text{RMSE} = 0.213\ e$, $r = 0.570$) and CM5 ($\text{RMSE} = 0.124\ e$, $r = 0.682$); accordingly, built-in heuristic charges are explicitly documented for packing and smoke tests, whereas production OPV MD requires `CalChem`/Gaussian/ORCA RESP charge and RB dihedral refinement or external Sobtop/ACPYPE `.itp` import.

# References
