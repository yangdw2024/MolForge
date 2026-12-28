# MolForge OPV Force-Field Scientific Benchmark & Known Boundaries

> Following Engineering Red Line 3 (*unit tests pass ≠ scientific correctness*), this document records exact verification metrics for `molforge-core::opv_forcefield` against both internal checks and **independent external references** (**Sobtop 2026.1.16** with official **GAFF2** parameter tables, **CalChem** native `B3LYP/6-31G(d,p)` RESP/CM5 charges, and **DynaMol** full-forcefield execution), and discloses known parameterization boundaries honestly.

## 1. Reproducible Internal Benchmark Command

```bash
python benchmarks/forcefield_validation/run_ff_benchmark.py
```

## 2. Internal & Contract Verification Metrics

| Component | Target Reference | Measured Metric | Status |
| :--- | :--- | :--- | :--- |
| 6-Term Ryckaert-Bellemans (`funct 3`) PES Fitter | Analytical BDT-Thiophene PES (`15°` grid, 24–25 pts, `kcal/mol` → `kJ/mol`) | $\text{RMSE} = 1.98 \times 10^{-7}\ \mathrm{kJ\;mol^{-1}}$ (live `PM6:Y6` showcase) | Verified |
| Planar $sp^2$ Improper Dihedrals (`funct 4`) | Conjugated rings (caffeine / PM6 / Y6 / 5 OPV fragments) | Emitted with `funct 4`, $\theta_0 = 180^\circ$, $k = 10.0\ \mathrm{kJ\;mol^{-1}}$ | Verified |
| Net Charge Neutrality (`normalize_atomic_charges`) | Exact integer total charge (`0`, `+1`, `-1`) | $|\sum q_i - Q_{\text{target}}| < 10^{-5}\ e$ | Verified |
| Live `CalChem` RESP Back-Injection (`refine_itp`) | `calchem_cli --task charges` (`B3LYP/6-31G(d,p)`, thiophene, 9 atoms) | `charge_model=esp`, `charges_patched=9`, `net_charge_after=-0.0` | Verified |
| Path Safety & External `.itp` Validation | Sobtop / ACPYPE / OpenFF `.itp` imports | Rejects absolute `#include` paths & drive letters | Verified |

## 3. External OPV Fragment Benchmark vs. Sobtop 2026.1.16 (GAFF2) & CalChem `B3LYP/6-31G(d,p)`

Five representative OPV conjugated fragments (generated via RDKit `ETKDGv3` + `MMFF94s`, Kekulé bond orders on 5-membered heterocycles and aromatic bonds on 6-membered rings so Sobtop's `atomtype` assigns canonical GAFF2 types: e.g., `cc`/`ss`/`ha`/`h4` for thiophene and `f`/`ca`/`ha` for fluorobenzene) were benchmarked directly against Sobtop 2026.1.16 (`ATOMTYPE_GFF2.DEF` / `bonded_param.dat` / `LJ_param.dat`), CalChem native Rust `B3LYP/6-31G(d,p)` (`--task charges`), and `DynaMol` CPU `f64` execution (`inspect-bundle` + 10-step `run-bundle`):

| Fragment | Atoms | Bonds | Bond $b_0$ MAE / Max (nm) | Bond $k_b$ MAPE | Angles | Angle $\theta_0$ MAE / Max (°) | Pairs (MF/Sob) | Dih (MF/Sob) | Imp (MF/Sob) | Default vs. RESP RMSE (e) / $r$ | Default vs. CM5 RMSE (e) / $r$ | DynaMol `inspect` / `run` |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| Thiophene (`c1ccsc1`) | 9 | 9 | 0.00136 / 0.00294 | 25.5% | 13 | 9.23 / 17.38 | 11 / 11 | 16 / 16 | 4 / 0 | 0.1502 / 0.829 | 0.0935 / 0.875 | PASS / PASS |
| Fluorobenzene (`Fc1ccccc1`) | 12 | 12 | 0.00013 / 0.00062 | 22.7% | 18 | 5.79 / 10.38 | 21 / 21 | 24 / 24 | 6 / 6 | 0.1695 / 0.476 | 0.0869 / 0.622 | PASS / PASS |
| Benzonitrile (`N#Cc1ccccc1`) | 13 | 13 | 0.00019 / 0.00073 | 24.5% | 19 | 6.63 / 10.75 | 23 / 21 | 26 / 24 | 6 / 6 | 0.1623 / 0.780 | 0.1186 / 0.855 | PASS / PASS |
| 2-Acetylthiophene (`CC(=O)c1cccs1`) | 14 | 14 | 0.00112 / 0.00294 | 20.9% | 22 | 6.51 / 17.38 | 21 / 21 | 26 / 29 | 5 / 1 | 0.2457 / 0.591 | 0.1219 / 0.778 | PASS / PASS |
| 2,1,3-Benzothiadiazole (`c1ccc2nsnc2c1`) | 13 | 14 | 0.00125 / 0.00432 | 25.1% | 21 | 6.46 / 12.37 | 22 / 22 | 30 / 30 | 6 / 6 | 0.2806 / 0.630 | 0.1691 / 0.719 | PASS / PASS |
| **Aggregate (5 fragments)** | **61** | **62** | **0.00080 / 0.00432** | — | **93** | **6.77 / 17.38** | — | — | — | **0.2127 / 0.570** | **0.1236 / 0.682** | **5/5 PASS** |

### External Runner Disclosure
- **ACPYPE** (`v2023.10.27`): Bundles only Linux/macOS `antechamber` binaries; native Windows ACPYPE execution requires a separate AmberTools `antechamber` installation (not available in the Windows benchmark host).
- **GROMACS `2026.3` (Windows host)**: `gmx grompp` / `mdrun` could not write `mdout.mdp` inside the Windows benchmark host due to an OS-level `fopen` `EACCES` (`Permission denied`, errno 13) observed identically across local `2026.3`, `2026.3-PLUMED`, and `2025.1` builds (while standard Python `open()` succeeded). Full-forcefield topology validation and dynamics execution were therefore verified natively via `DynaMol` (`inspect-bundle` + `run-bundle` CPU `f64`, 5/5 fragments passed plus 136-atom `PM6:Y6:CF:DIO` `3dc` slab). Re-running `gmx grompp -maxwarn 0` on a Linux/HPC host with standard filesystem permissions remains part of external cross-validation.

## 4. Honest Parameterization Boundaries (When to Use External QC/FF Refinement)

1. **Built-in Partial Charges (`electronegativity heuristic`)**: As quantified above, default heuristic charges deviate substantially from `B3LYP/6-31G(d,p)` **RESP** ($\text{RMSE} = 0.213\ e$, $r = 0.570$) and **CM5** ($\text{RMSE} = 0.124\ e$, $r = 0.682$). They are suitable **only** for initial packing, energy minimization, and geometry smoke tests. For production OPV morphology, miscibility, or charge-transport MD, **always refine `.itp` charges via `CalChem` (`--task charges`) / Gaussian / ORCA RESP or CM5** using `POST /api/opv/refine_itp` (verified live on thiophene: `charges_patched=9`, `net_charge_after=-0.0`).
2. **Five-Membered Ring & Exocyclic Angles ($\theta_0$) and Force Constants ($k_b$)**: Simplified built-in GAFF2 bond-length lookup tables closely track Sobtop GAFF2 ($\text{MAE} = 0.00080\ \mathrm{nm}$ across 62 bonds, max $0.00432\ \mathrm{nm}$), but simplified angle templates (e.g., $120.0^\circ$ / $109.5^\circ$ on 5-membered thiophene) yield $\text{MAE} = 6.77^\circ$ (max $17.38^\circ$) and $\sim 21\text{--}26\%$ bond force-constant MAPE versus full Sobtop GAFF2. For production MD of strained 5-membered heterocycles or fused acceptors, import external Sobtop/ACPYPE/OpenFF `.itp` topologies via `/api/opv/import_itp` or refine with Hessian-derived force constants.
3. **Inter-Ring Conjugated Torsions**: Default GAFF2 dihedrals under-predict or misplace torsional barriers in non-fullerene acceptors (e.g., Y6 / L8-BO core–IC wings). Use `molforge_fit_dihedral_rb` on relaxed DFT PES scans to inject accurate `funct 3` RB overrides.
4. **Heavy Transition Metals & Perovskites**: Built-in GAFF2 tables cover organic semiconductor elements (`C, H, N, O, S, Se, F, Cl, Br, I, Si, B, P`); organometallic complexes require external Sobtop/MCPB `.itp` import via `/api/opv/import_itp`.
