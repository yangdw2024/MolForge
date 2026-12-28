# 8-Repository OPV Ecosystem Showcase (`PM6 : Y6 : CF : DIO`)

This self-contained, zero-hardcoding script demonstrates MolForge Studio's role as the preprocessing compiler and provenance hub across the OPV ecosystem:

1. **Upstream literature ingestion (`osc-papers-daily`)**: Batch-validates `opv.molecule.v1` JSONL records with `n=1` polymer repeat-unit guardrails and 16-rule OSC linting.
2. **2D ChemDraw publication output**: Loads the PM6 donor core and exports an `OscBold` `.cdxml` file.
3. **Multi-component evaporation slab**: Assembles `PM6` (2) + `Y6` (2) + chloroform `CF` (6) + additive `DIO` (1) with a 30 Å Z vacuum gap (`3dc`).
4. **QC torsion coupling (`opv.qc_couplings.v1`)**: Fits a 6-term Ryckaert-Bellemans inter-ring dihedral potential from a 25-point PES scan.
5. **MD bundle + QC→ITP refinement**: Exports a zero-drive-path `dynamol.run_bundle.v1` (`evap_z_nm`, `energygrps`, `thin_film_3dc`, Slurm script), patches `ff.itp` via `/api/opv/refine_itp`, and writes an `ecofig.style.v1` plot theme (`acs-bold`, `okabe-ito`, 600 DPI).
6. **Visualization handoff & provenance check**: Generates a `molnova.scene.v1` handoff manifest (dry-run) and runs the standalone SHA-256 `verify_provenance.py` verifier.

## Run

```bash
# Terminal 1: start native Rust core server
MOLFORGE_PORT=18775 molforge-server

# Terminal 2: execute the end-to-end showcase
python examples/ecosystem_8repo_showcase/run_showcase.py \
  --server http://127.0.0.1:18775 \
  --token "$MOLFORGE_AUTH_TOKEN" \
  --out ./showcase_out
```
