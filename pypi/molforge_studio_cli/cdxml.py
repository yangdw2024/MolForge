"""Native RDKit UTF-8 CDXML-to-SMILES extractor for MolForge Studio CLI."""

from __future__ import annotations

import csv
from pathlib import Path
from typing import Any


def extract_cdxml_mols(
    path: str | Path,
    *,
    skip_small_fragments: bool = True,
    min_heavy_atoms: int = 6,
) -> list[dict[str, Any]]:
    """
    Parse a ChemDraw `.cdxml` file via RDKit `Chem.MolsFromCDXML` using a UTF-8
    text stream (safe on Unicode/Chinese paths on Windows and preserves nested
    ChemDraw superatoms without fragmenting).
    """
    try:
        from rdkit import Chem
        from rdkit.Chem import rdMolDescriptors
    except ImportError as exc:
        raise RuntimeError(
            "RDKit is required for CDXML extraction. Install with `pip install rdkit`."
        ) from exc

    file_path = Path(path)
    if not file_path.is_file():
        raise FileNotFoundError(f"CDXML file not found: {file_path}")

    xml_text = file_path.read_text(encoding="utf-8", errors="replace")
    raw_mols = [m for m in Chem.MolsFromCDXML(xml_text) if m is not None]
    if not raw_mols:
        return []

    if skip_small_fragments:
        large = [m for m in raw_mols if m.GetNumHeavyAtoms() >= min_heavy_atoms]
        if large:
            raw_mols = large

    total = len(raw_mols)
    records: list[dict[str, Any]] = []
    for idx, rmol in enumerate(raw_mols, 1):
        name = file_path.stem if total == 1 else f"{file_path.stem}_{idx}"
        records.append(
            {
                "file": file_path.name,
                "mol_index": idx,
                "name": name,
                "formula": rdMolDescriptors.CalcMolFormula(rmol),
                "heavy_atoms": int(rmol.GetNumHeavyAtoms()),
                "smiles": Chem.MolToSmiles(rmol, isomericSmiles=True, canonical=True),
            }
        )
    return records


def batch_extract_cdxml(
    target: str | Path,
    out_csv: str | Path,
    *,
    skip_small_fragments: bool = True,
    min_heavy_atoms: int = 6,
) -> list[dict[str, Any]]:
    """Extract SMILES from a single `.cdxml` file or recursively from a folder into UTF-8-SIG CSV."""
    root = Path(target)
    files = [root] if root.is_file() else sorted(root.rglob("*.cdxml"))
    all_rows: list[dict[str, Any]] = []
    for f in files:
        rel = f.name if root.is_file() else str(f.relative_to(root)).replace("\\", "/")
        for rec in extract_cdxml_mols(
            f,
            skip_small_fragments=skip_small_fragments,
            min_heavy_atoms=min_heavy_atoms,
        ):
            rec["file"] = rel
            all_rows.append(rec)

    out_path = Path(out_csv)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    fieldnames = ["file", "mol_index", "name", "formula", "heavy_atoms", "smiles"]
    with out_path.open("w", newline="", encoding="utf-8-sig") as fp:
        writer = csv.DictWriter(fp, fieldnames=fieldnames)
        writer.writeheader()
        writer.writerows(all_rows)
    return all_rows
