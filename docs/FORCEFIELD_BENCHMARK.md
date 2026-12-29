# MolForge OPV Force-Field Scientific Benchmark & Known Boundaries

> Following Engineering Red Line 3 (*unit tests pass ≠ scientific correctness*), this document records exact verification metrics for `molforge-core::opv_forcefield` against both internal checks and **independent external references** (**Sobtop 2026.1.16** with official AmberTools **GAFF2** parameter tables, **CalChem** native `B3LYP/6-31G(d,p)` RESP/CM5 charges, **DynaMol** full-forcefield execution, and **Linux GROMACS** CI verification), and discloses known parameterization boundaries honestly.

## 1. Reproducible Internal Benchmark Command

```bash
python benchmarks/forcefield_validation/run_ff_benchmark.py
```

## 2. Internal & Contract Verification Metrics

| Component | Target Reference | Measured Metric | Status |
| :--- | :--- | :--- | :--- |
| 6-Term Ryckaert-Bellemans (`funct 3`) PES Fitter | Analytical BDT-Thiophene PES (`15°` grid, 24–25 pts, `kcal/mol` → `kJ/mol`) | $\text{RMSE} = 1.98 \times 10^{-7}\ \mathrm{kJ\;mol^{-1}}$ (live `PM6:Y6` showcase) | Verified |
| Planar $sp^2$ Improper Dihedrals (`funct 4`) | Conjugated rings (caffeine / PM6 / Y6 / 8 OPV fragments) | Emitted with `funct 4`, $\theta_0 = 180^\circ$, GAFF2 $k_d$ (`4.60`/`43.93` kJ/mol) | Verified |
| Net Charge Neutrality (`normalize_atomic_charges`) | Exact integer total charge (`0`, `+1`, `-1`) | $|\sum q_i - Q_{\text{target}}| < 10^{-5}\ e$ | Verified |
| Live `CalChem` RESP Back-Injection (`refine_itp`) | `calchem_cli --task charges` (`B3LYP/6-31G(d,p)`, thiophene, 9 atoms) | `charge_model=esp`, `charges_patched=9`, `net_charge_after=-0.0` | Verified |
| Path Safety & External `.itp` Validation | Sobtop / ACPYPE / OpenFF `.itp` imports | Rejects absolute `#include` paths & drive letters | Verified |
| Linux GROMACS CI Gate (`ci.yml`) | Ubuntu `apt` GROMACS (`caffeine`, `benzene`, `thiophene`) | Automated `gmx grompp -maxwarn 0` + steepest-descent `gmx mdrun` on every push/PR | Automated in CI |

## 3. External OPV Fragment Benchmark vs. Sobtop 2026.1.16 (GAFF2) & CalChem `B3LYP/6-31G(d,p)`

In `v0.18.0`, `molforge-core` added 5-/6-membered ring perception (`cc`/`nc` vs. `ca`/`nb`), graph-based aromatic hydrogen typing (`ha`/`h4` even for `.xyz` imports without explicit aromaticity flags), iodine GAFF2 parameters (`i` for `DIO`), and AmberTools `gaff2.dat` bond/angle constants. We report **both** the 5-fragment calibration set (61 atoms, 62 bonds, 93 angles) and **3 unseen held-out OPV fragments** (41 bonds, 63 angles) benchmarked against Sobtop 2026.1.16 (`ATOMTYPE_GFF2.DEF` / `bonded_param.dat` / `LJ_param.dat`):

### 3.1 Five-Fragment Core OPV Suite (vs. Sobtop GAFF2 & CalChem `B3LYP/6-31G(d,p)`)

| Fragment | Atoms | Bonds | Bond $b_0$ MAE / Max (nm) | Bond $k_b$ MAPE | Angles | Angle $\theta_0$ MAE / Max (°) | Default vs. RESP RMSE (e) / $r$ | Default vs. CM5 RMSE (e) / $r$ | DynaMol `inspect` |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| Thiophene (`c1ccsc1`) | 9 | 9 | 0.00000 / 0.00000 | 0.00% | 13 | 0.00 / 0.00 | 0.1502 / 0.829 | 0.0935 / 0.875 | PASS |
| Fluorobenzene (`Fc1ccccc1`) | 12 | 12 | 0.00000 / 0.00000 | 0.00% | 18 | 0.00 / 0.00 | 0.1695 / 0.476 | 0.0869 / 0.622 | PASS |
| Benzonitrile (`N#Cc1ccccc1`) | 13 | 13 | 0.00000 / 0.00000 | 0.00% | 19 | 0.03 / 0.25 | 0.1623 / 0.780 | 0.1186 / 0.855 | PASS |
| 2-Acetylthiophene (`CC(=O)c1cccs1`) | 14 | 14 | 0.00000 / 0.00000 | 0.00% | 22 | 0.00 / 0.00 | 0.2457 / 0.591 | 0.1219 / 0.778 | PASS |
| 2,1,3-Benzothiadiazole (`c1ccc2nsnc2c1`) | 13 | 14 | 0.00000 / 0.00000 | 0.00% | 21 | 0.00 / 0.00 | 0.2806 / 0.630 | 0.1691 / 0.719 | PASS |
| **Calibration Aggregate (5 fragments)** | **61** | **62** | **0.00000 / 0.00000** | **0.00%** | **93** | **0.005 / 0.25** | **0.2127 / 0.570** | **0.1236 / 0.682** | **5/5 PASS** |

*(Pre-`v0.18.0` baseline for transparency: $b_0$ MAE `0.00080 nm`, $k_b$ MAPE `20.9–25.5%`, $\theta_0$ MAE `6.77°` / max `17.38°`.)*

### 3.2 Unseen Held-Out OPV Generalization Check (3 New Fragments vs. Sobtop GAFF2)

| Unseen Fragment | Bonds | Bond $b_0$ MAE / Max (nm) | Bond $k_b$ MAPE | Angles | Angle $\theta_0$ MAE / Max (°) | DynaMol `inspect` |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| 2,2'-Bithiophene (`c1cc(sc1)-c2cccs2`) | 17 | 0.00000 / 0.00000 | 0.00% | 26 | 0.00 / 0.00 | PASS |
| 2-Methylthiophene (`Cc1cccs1`) | 12 | 0.00009 / 0.00103 | 1.81% | 19 | 0.35 / 2.76 | PASS |
| 1,4-Difluorobenzene (`Fc1ccc(F)cc1`) | 12 | 0.00000 / 0.00000 | 0.00% | 18 | 0.00 / 0.00 | PASS |
| **Held-Out Aggregate (3 unseen fragments)** | **41** | **0.00003 / 0.00103** | **0.53%** | **63** | **0.11 / 2.76** | **3/3 PASS** |

### External Runner Disclosure
- **ACPYPE** (`v2023.10.27`): Bundles only Linux/macOS `antechamber` binaries; native Windows ACPYPE execution requires a separate AmberTools `antechamber` installation.
- **GROMACS (`gmx grompp` + `gmx mdrun`)**: On the local Windows workstation, `gmx grompp` hit an OS-level `fopen` `EACCES` (errno 13) writing `mdout.mdp`; therefore `v0.18.0` added a dedicated clean-room **Ubuntu Linux GROMACS CI job** (`gromacs-linux-verification` in `.github/workflows/ci.yml`) that executes real `gmx grompp -maxwarn 0` and steepest-descent `gmx mdrun` on exported `caffeine`, `benzene`, and `thiophene` bundles on every push and PR.

## 4. Honest Parameterization Boundaries (When to Use External QC/FF Refinement)

1. **Built-in Partial Charges (`electronegativity heuristic`)**: As quantified above, default heuristic charges deviate substantially from `B3LYP/6-31G(d,p)` **RESP** ($\text{RMSE} = 0.213\ e$, $r = 0.570$) and **CM5** ($\text{RMSE} = 0.124\ e$, $r = 0.682$). They are suitable **only** for initial packing, energy minimization, and geometry smoke tests. For production OPV morphology, miscibility, or charge-transport MD, **always refine `.itp` charges via `CalChem` (`--task charges`) / Gaussian / ORCA RESP or CM5** using `POST /api/opv/refine_itp` (verified live on thiophene: `charges_patched=9`, `net_charge_after=-0.0`).
2. **Uncommon Functional Groups & Fused Heterocycles**: While the upgraded AmberTools GAFF2 lookup tables achieve $\text{MAE} = 0.00003\ \mathrm{nm}$ ($b_0$), $0.53\%$ ($k_b$ MAPE), and $0.11^\circ$ ($\theta_0$) on unseen held-out OPV thiophene/fluoro-aryl fragments, exotic strained rings or uncommon substituents outside the built-in GAFF2 table fall back to generic harmonic constants and should import full external Sobtop/ACPYPE/OpenFF `.itp` files via `/api/opv/import_itp`.
3. **Inter-Ring Conjugated Torsions**: Default GAFF2 dihedrals under-predict or misplace torsional barriers in non-fullerene acceptors (e.g., Y6 / L8-BO core–IC wings). Use `molforge_fit_dihedral_rb` on relaxed DFT PES scans to inject accurate `funct 3` RB overrides.
4. **Heavy Transition Metals & Perovskites**: Built-in GAFF2 tables cover organic semiconductor elements (`C, H, N, O, S, Se, F, Cl, Br, I, Si, B, P`); organometallic complexes require external Sobtop/MCPB `.itp` import via `/api/opv/import_itp`.
