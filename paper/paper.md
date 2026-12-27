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
  - name: Department of Chemistry, Yanbian University, Yanji, China
    index: 1
date: 27 December 2026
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

- **Native Rust Core (`molforge-core`)**: Implements 2D/3D molecular graph modeling, lossless `.cdxml` roundtrip I/O with an `OscBold` publication preset, a 16-rule OSC 2D linter, dual-monomer GCD-simplified copolymer assembly, SVD face-on $\pi$-$\pi$ dimer construction, collision-avoiding 3D periodic blend-box packing (`build_periodic_blend_box_3d`), and chemical-environment GAFF2 typing [@wang2004gaff].
- **QC-Coupled Force-Field Engine (`opv_forcefield.rs`)**: Emits self-contained GROMACS topologies (`system.gro`, `system.top`, `ff.itp`, `md.mdp`) featuring GAFF2-typed harmonic bond/angle lookup tables for OPV heterocycles (thiophene, benzothiadiazole, carbonyl, nitrile, halogenated aromatics), `[ pairs ]` (1-4 nonbonded interactions), periodic $sp^2$ `[ dihedrals ]` impropers (`funct 4`), and least-squares 6-term Ryckaert-Bellemans dihedral fitting (`funct 3`) [@ryckaert1978molecular] from relaxed QC potential energy surface scans. External `.itp` files from Sobtop, ACPYPE, or OpenFF can be imported and validated for charge neutrality and path safety (rejecting absolute `#include` paths).
- **Native HTTP & Stdio MCP Server (`molforge-server`)**: Provides a single compiled binary (`windows-x64`, `linux-x64`, `macos-arm64`) supporting both fail-closed localhost HTTP (`Host`/`Origin`/Bearer-token guarded) and `--mcp` stdio JSON-RPC 2.0 mode exposing 8 OPV/molecular tools (`molforge_health`, `molforge_build_preset`, `molforge_import_xyz`, `molforge_build_blend_box_3d`, `molforge_fit_dihedral_rb`, `molforge_export_opv_molecule`, `molforge_export_md_bundle`, and `molforge_validate_itp`). The npm (`@yangdw2024/molforge`) and PyPI (`molforge-studio`) CLI wrappers automatically download, SHA-256 verify, and cache the matching `molforge-server` release binary on first run.
- **Reproducible Provenance & Ecosystem Handoff**: Every exported MD bundle generates relative-path GROMACS [@abraham2015gromacs] / DynaMol inputs, optional `thin_film_3dc` slab electrostatics, Slurm/PBS/LSF submission scripts, a `molnova.scene.v1` visualization manifest, and a standalone zero-dependency `verify_provenance.py` script that validates the SHA-256 hash chain recorded in `bundle.json`.

# Verification and Reproducible Benchmark

MolForge Studio includes an automated test suite spanning 51 Rust unit and integration tests (covering `.cdxml` roundtrip, stereocenter/aromaticity perception, 54-molecule valence parity, RB dihedral least-squares recovery to $<10^{-4}\ \text{kJ mol}^{-1}$ RMSE, GAFF2 heterocycle bond/angle lookup, $sp^2$ improper emission, external `.itp` security validation, and MCP JSON-RPC tool calls) alongside Vitest frontend tests and a strict static engineering-redlines gatekeeper.

A self-contained benchmark script (`examples/opv_pm6_y6_demo/run_demo.py`) demonstrates the full PM6:Y6 binary donor:acceptor closed loop—importing planar PM6 (`C/H/S/F/O`) and Y6 (`C/H/S/N/F/O`) conjugated cores, packing a periodic 3D blend box, fitting an inter-ring RB torsion potential, exporting a `3dc` thin-film `dynamol.run_bundle.v1` with Slurm provenance, executing `verify_provenance.py`, and running directly on DynaMol.

# References
