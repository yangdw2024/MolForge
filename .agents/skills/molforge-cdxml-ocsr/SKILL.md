---
name: molforge-cdxml-ocsr
description: >-
  End-to-end MolForge workflow for ChemDraw CDXML-to-SMILES batch extraction (UTF-8 RDKit stream),
  3D conformer generation (ETKDGv3 + MMFF94s/UFF), four-engine quantum-chemistry input export
  (Gaussian .gjf, ORCA .inp, CalChem .xyz, REST ctrl.in), and GPU-accelerated literature image /
  full-PDF OCSR extraction (PyMuPDF 300 DPI + MolDetv2-Doc-n + pastel shading cleaner + local
  library lookup + MolScribe + InChIKey dedup + review.html). Use when extracting SMILES from
  .cdxml files, converting molecular images or research PDFs into validated 2D/3D structures, or
  batch-generating Gaussian/ORCA/CalChem/REST input files.
---

# MolForge CDXML, QC Input & Literature OCSR Workflow

Reusable workflow for turning ChemDraw drawings (`.cdxml`), literature screenshots, and full research PDFs into verified SMILES, 3D geometries, and ready-to-run quantum-chemistry input cards across **Gaussian**, **ORCA**, **CalChem**, and **REST**.

---

## 1. Environment & Runtime Detection (Zero Hardcoding)

Configure or auto-detect these paths via environment variables or runtime discovery — never hardcode machine-specific drive paths in committed scripts:

| Variable | Purpose |
| --- | --- |
| `MOLFORGE_OCSR_PYTHON` | Isolated GPU Python env containing `torch` (CUDA), `molscribe`, `pymupdf`, `ultralytics`, `rdkit`, `albumentations==1.1.0`, `OpenNMT-py==2.2.0` |
| `MOLFORGE_OCSR_MODELS_DIR` | Root directory storing downloaded weights (`molscribe/swin_base_char_aux_1m.pth`, `moldetv2/moldet_v2_yolo11n_960_doc.pt`) |
| `MOLFORGE_MOLDET_CKPT` | Optional explicit path to `moldet_v2_yolo11n_960_doc.pt` |
| `MOLFORGE_MOLSCRIBE_CKPT` | Optional explicit path to `swin_base_char_aux_1m.pth` |

Probe availability first:

```bash
python -B MolForge/scripts/ocsr_cli.py --probe
```

### Modern PyTorch / Windows Compatibility Shims (`ocsr_worker.py`)
When running `MolScribe` on modern CUDA PyTorch stacks (e.g., PyTorch 2.6+/2.11+):
- Install `albumentations==1.1.0` and `OpenNMT-py==2.2.0` with `--no-deps` (avoiding downgrade conflicts with `ultralytics` / `torch`).
- Patch `torch.load` with `weights_only=False` for legacy checkpoints containing `argparse.Namespace`.
- Shim removed `timm 1.x` internals (`timm.models.helpers`, `_init_vit_weights`) and stub `torchtext` (unused at inference).
- Replace `multiprocessing.Pool` with an in-process pool on Windows to prevent single-image/batch spawn deadlocks.

---

## 2. Workflows & Commands

### A. Batch `.cdxml` → Canonical SMILES CSV
Always parse `.cdxml` via RDKit `Chem.MolsFromCDXML(Path(f).read_text(encoding="utf-8"))` instead of `obabel.exe` or `Chem.MolsFromCDXMLFile`:
- Avoids OpenBabel fragmenting nested ChemDraw superatoms/abbreviations.
- Bypasses Windows ANSI `fopen` failures on Unicode/Chinese file paths.
- Automatically filters isolated annotation noise fragments (`heavy_atoms < 6`) when full molecules are present on the canvas.

Using the published CLI (`molforge-studio`):
```bash
molforge --cdxml <file_or_dir> --out <output_smiles.csv>
```

Programmatic module:
- `MolForge/molforge/io/readers/cdxml_reader.py` (`read_cdxml_rdkit_mols`, `read_cdxml_to_documents`, `CdxmlReader`)
- `pypi/molforge_studio_cli/cdxml.py` (`extract_cdxml_mols`, `batch_extract_cdxml`)

### B. SMILES → 3D Geometry → 4-Engine QC Inputs
1. Parse SMILES with RDKit; if `*` dummy atoms exist (polymer brackets or unresolved nicknames), cap `*` with `H` and record `capped_dummy_with_h=True` in `manifest.csv`.
2. `Chem.AddHs` → `AllChem.ETKDGv3(randomSeed=42, useRandomCoords=True)` → relax with `MMFFOptimizeMolecule(maxIters=200)` (fallback `UFFOptimizeMolecule` when MMFF lacks parameters, e.g., iodine).
3. Wrap into MolForge `MoleculeDocument` via `mol_from_rdkit` and export using native builders:
   - **Gaussian** (`.gjf`): `generate_gaussian_gjf(doc, ...)`
   - **ORCA** (`.inp`): `export_document_to_orca_inp(doc)`
   - **CalChem** (`.xyz`): `export_document_to_xyz(doc, path)` (run with `calchem_cli --task energy --method rks --xc b3lyp --basis def2-svp --rij <mol>.xyz`)
   - **REST** (`ctrl.in`): `generate_rest_ctrl_in(doc, ...)` (each molecule in its own directory `<name>/ctrl.in`)

### C. Single Literature Image → Verified Molecule + QC Cards
```bash
python -B MolForge/scripts/ocsr_cli.py <mol_image.png> \
  --verify-png <side_by_side_compare.png> \
  --export-qc <qc_output_dir>
```

### D. Full Research PDF → Detected Crops + Review Report
```bash
python -B MolForge/scripts/ocsr_cli.py <paper.pdf> \
  --library <verified_smiles.csv> \
  --out-dir <pdf_ocsr_out_dir> \
  --dpi 300
```

Pipeline stages (`MolForge/molforge/io/pdf_ocsr_pipeline.py` + `pdf_ocsr_worker.py`):
1. **300 DPI Render**: `PyMuPDF` renders full pages while extracting native text-layer labels near/below each detection box.
2. **Whole-Page Detection**: `MolDetv2-Doc-n` (`imgsz=960`, `conf=0.35`, `iou=0.70`), expand 4 px + pad 16 px white border to prevent clipping halogen/alkyl subscripts.
3. **Pastel Shading Removal**: HSV filter removes light purple/blue ring fills common in top-tier materials journals while preserving black bonds and saturated heteroatom labels.
4. **Local Library Priority Lookup**: Normalized text labels match `--library` CSV (`LIBRARY_EXACT_MATCH`) with zero OCSR error for known hosts (e.g., `PM6`, `L8-BO`, `Y6`, `D18`).
5. **GPU Batch Inference & Gating**: `MolScribe` runs in an isolated worker (PyTorch 2.6+/timm 1.x compat patch + in-process pool to avoid Windows `multiprocessing.Pool` deadlocks).
6. **InChIKey Dedup & Export**: Deduplicate strictly by RDKit 27-char `InChIKey` (never cross-page pHash). Outputs `accepted.sdf`, `results.json`, red-circle low-confidence overlays, and interactive `review.html`.

### E. Large-Scale Corpus SMILES Completion (100+ PDFs)
When backfilling missing SMILES for a large multi-paper database:
1. **Skip PubChem name search for paper acronyms**: Empirical hit rate is `0%` (`0/150`) on lab abbreviations (e.g., `L8-BO-C5`, `PY-DT`, `O6R-4F`). Go straight to local registries, CDXML, `norm_key` alias recovery, and local PDF OCSR.
2. **Smart page selection + RapidOCR label binding**: Score pages containing `Figure 1`/`Scheme 1`/target material names (typically 2–4 pages/PDF), run `MolDetv2-Doc-n` + pastel shading removal, and run `rapidocr_onnxruntime` on an extended bottom strip (`+42 px`) to match rasterized labels in RSC/Wiley figures.
3. **Crash-proof per-PDF checkpointing**: Flush `done.json` and append `candidates.jsonl` **after every single PDF**, and wrap the batch in an auto-skip supervisor logging native C-level crashes (`0xC0000005` / `-1073741819`) to `skipped_bad_pdfs.json` so long GPU runs never lose progress.
4. **Export prioritized visual review packets**: Group unresolved Tier-C/high-frequency materials by device-row impact (`wave1_top50.json`, `review_smiles_queue.html`) for VLM/human + RDKit 2D render + HRMS formula verification.

---

## 3. Quality Guardrails & Honest Boundaries

- **Never use loose pHash for cross-page chemical deduplication**: Ortho/meta/para halogen isomers differ by only 1–3 bits and would be wrongly merged.
- **Check polymer end-caps explicitly**: ChemDraw polymer repeat units drawn with a dangling single bond instead of explicit `-H` convert to terminal `-CH3` in SMILES. Always inspect capped monomers visually.
- **Standardize polymers to `n=1` H-capped repeat units**: Never mix `n=3`/`n=4` oligomers (`PM6`, `D18`, `PBDB-T`) with `n=1` monomers (`PTQ10`, `P3HT`) in ML descriptor lakes — extensive RDKit features (`MolWt`, `TPSA`, `HeavyAtoms`) suffer 3–4× distortion. Store a dedicated `repeat_unit_smiles` (`n=1`) field for feature computation; for random terpolymers, store `unit1_smiles` + `unit2_smiles` + `unit1_mol_frac` and weight-average descriptors.
- **Empirical `MolScribe` limits on real OPV papers (720 direct-matched missing materials across 671 PDFs)**:
  - `70.0%` (`504/720`) emit `*` (`[...]n` polymer brackets or `384×384` breakdown on large fused rings).
  - `20.3%` (`146/720`) fail RDKit sanitization (invalid valence / broken ring closure).
  - Only `9.7%` (`70/720`) parse as valid RDKit SMILES, and `42/70` exceed `65` heavy atoms where alkyl subscripts (`C4H9` vs `C2H5`) are frequently misread.
  - **Rule**: Keep strict auto-accept gating (`single_frag`, `conf >= 0.80`, `low_conf_atoms == 0`, `!is_polymer`, `heavy_atoms <= 65`, or verified HRMS formula match). Always route flagged OPV polymers/NFAs to visual/VLM review packets (`review.html`).
- **Small molecules / intermediates are the sweet spot**: `MolScribe` achieves high precision on `< 40` heavy-atom building blocks, additives, and small molecules (verified `caffeine`, `opv_core`, and `617` clean small-molecule intermediates extracted across 213 PDFs).

---

## 4. Verification Checklist

1. **CDXML extraction**: Compare extracted formulas, atom counts, charge/multiplicity, and canonical 2D molecular graphs against any available reference `.gjf`/`.sdf` files.
2. **QC input round-trip**: Re-parse generated `.gjf`, `.xyz`, and `ctrl.in` with MolForge parsers (`parse_gjf_to_document`, `parse_xyz_to_document`, `parse_rest_ctrl_to_document`) to confirm matching atom counts.
3. **Engine smoke test**: Run at least one real single-point calculation (e.g., `calchem_cli` with `RAYON_NUM_THREADS<=8`) and verify SCF convergence.
4. **OCSR visual closed loop**: Always inspect the generated side-by-side comparison PNG or `review.html` (source overlay vs. cleaned crop vs. RDKit 2D render) before committing structures to downstream simulations.
