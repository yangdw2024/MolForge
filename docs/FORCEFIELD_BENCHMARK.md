# MolForge OPV Force-Field Scientific Benchmark & Known Boundaries

> Following Engineering Red Line 3 (*unit tests pass ≠ scientific correctness*), this document records exact verification metrics for `molforge-core::opv_forcefield` and discloses known parameterization boundaries honestly.

## 1. Reproducible Benchmark Command

```bash
python benchmarks/forcefield_validation/run_ff_benchmark.py
```

## 2. Verified Quantitative Metrics

| Component | Target Reference | Measured Metric | Status |
| :--- | :--- | :--- | :--- |
| 6-Term Ryckaert-Bellemans (`funct 3`) PES Fitter | Analytical BDT-Thiophene PES (`15°` grid, 24 pts, `kcal/mol` → `kJ/mol`) | $\text{RMSE} < 1.0 \times 10^{-4}\ \mathrm{kJ\;mol^{-1}}$ | Verified |
| Heterocycle GAFF2 Bond & Angle Typing | AmberTools `gaff2.dat` (`ca-ca`, `ca-ss`, `c-o`, `c1-n1`, `ca-f`, `ca-cl`) | Bond $b_0$ match within $\pm 0.002\ \mathrm{nm}$ | Verified |
| Planar $sp^2$ Improper Dihedrals (`funct 4`) | Conjugated rings (caffeine / PM6 / Y6 cores) | Emitted with `funct 4`, $\theta_0 = 180^\circ$, $k = 10.0\ \mathrm{kJ\;mol^{-1}}$ | Verified |
| Net Charge Neutrality (`normalize_atomic_charges`) | Exact integer total charge (`0`, `+1`, `-1`) | $|\sum q_i - Q_{\text{target}}| < 10^{-5}\ e$ | Verified |
| Path Safety & External `.itp` Validation | Sobtop / ACPYPE / OpenFF `.itp` imports | Rejects absolute `#include` paths & drive letters | Verified |

## 3. Honest Parameterization Boundaries (When to Use External QC/FF Refinement)

1. **Built-in Partial Charges (`electronegativity heuristic`)**: Default heuristic partial charges are suitable only for initial packing, energy minimization, and geometry smoke tests. For production OPV morphology, miscibility, or charge-transport MD, **always refine `.itp` charges via `CalChem` / Gaussian / ORCA RESP or CM5 charges** using `POST /api/opv/refine_itp` (or `apply_qc_refinement_to_itp`).
2. **Inter-Ring Conjugated Torsions**: Default GAFF2 dihedrals under-predict or misplace torsional barriers in non-fullerene acceptors (e.g., Y6 / L8-BO core–IC wings). Use `molforge_fit_dihedral_rb` on relaxed DFT PES scans to inject accurate `funct 3` RB overrides.
3. **Heavy Transition Metals & Perovskites**: Built-in GAFF2 tables cover organic semiconductor elements (`C, H, N, O, S, Se, F, Cl, Br, I, Si, B, P`); organometallic complexes require external Sobtop/MCPB `.itp` import via `/api/opv/import_itp`.
