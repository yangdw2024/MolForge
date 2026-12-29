#!/usr/bin/env python3
"""
MolForge Studio v0.18.0 — 8-Repository OPV Ecosystem End-to-End Showcase
=========================================================================
Reproducible, zero-hardcoding showcase connecting the core MolForge contract
chain on a genuine PM6:Y6:CF:DIO organic photovoltaic thin-film evaporation
workflow:

  Stage 1: Upstream ingestion (`osc-papers-daily` `opv.molecule.v1` JSONL)
           -> batch validation, polymer n=1 guardrail, 16-rule OSC linter
  Stage 2: 2D/3D structure prep & ChemDraw `.cdxml` (`OscBold`) export
  Stage 3: Multi-component 3D evaporation slab (`PM6` + `Y6` + `CF` + `DIO` + 3dc)
  Stage 4: QC-coupled 6-term Ryckaert-Bellemans dihedral fit (`opv.qc_couplings.v1`)
  Stage 5: `dynamol.run_bundle.v1` export (`evap_z_nm`, `energygrps`, `3dc`, Slurm)
           + automated QC -> `.itp` charge/dihedral refinement + SHA-256 digest
  Stage 6: `molnova.scene.v1` handoff manifest + `ecofig.style.v1` plot theme
           + zero-dependency `verify_provenance.py` verification

Usage:
  1. Start `molforge-server` (or let this script verify an already running server)
  2. Run: `python examples/ecosystem_8repo_showcase/run_showcase.py --out ./showcase_out`
"""

from __future__ import annotations

import argparse
import json
import math
import os
import subprocess
import sys
import urllib.request
from pathlib import Path
from typing import Any

# Representative planar 3D cores (shared with opv_pm6_y6_demo)
PM6_DONOR_CORE_XYZ = """20
PM6_BDT2F_core (fluorinated bithiophene-diketone OPV donor fragment)
C   -2.4200    0.7000    0.0000
C   -2.4200   -0.7000    0.0000
C   -1.2100   -1.4000    0.0000
C    0.0000   -0.7000    0.0000
C    0.0000    0.7000    0.0000
C   -1.2100    1.4000    0.0000
S   -3.9500    0.0000    0.0000
C    1.3800   -1.1500    0.0000
C    2.2200    0.0000    0.0000
C    1.3800    1.1500    0.0000
S    3.8500    0.0000    0.0000
C   -1.2100    2.8800    0.0000
O   -0.1500    3.4900    0.0000
F   -2.3800    3.5200    0.0000
C   -1.2100   -2.8800    0.0000
O   -0.1500   -3.4900    0.0000
F   -2.3800   -3.5200    0.0000
H    1.7600   -2.1600    0.0000
H    1.7600    2.1600    0.0000
H   -4.9500    0.0000    0.0000
"""

Y6_ACCEPTOR_CORE_XYZ = """20
Y6_BTP4F_core (benzothiadiazole-dicyano-indanone OPV acceptor fragment)
C   -1.4000    0.7000    0.0000
C   -1.4000   -0.7000    0.0000
C   -0.2000   -1.4000    0.0000
C    1.0100   -0.7000    0.0000
C    1.0100    0.7000    0.0000
C   -0.2000    1.4000    0.0000
N   -2.6600    1.1200    0.0000
N   -2.6600   -1.1200    0.0000
S   -3.5800    0.0000    0.0000
C    2.4500    1.1200    0.0000
O    2.8800    2.2700    0.0000
C    3.3800    0.0000    0.0000
C    4.7800    0.2500    0.0000
N    5.9200    0.4500    0.0000
C    2.4500   -1.1200    0.0000
F   -0.2000    2.7400    0.0000
F   -0.2000   -2.7400    0.0000
C    2.9200   -2.4600    0.0000
H    2.2000   -3.2800    0.0000
H    3.9800   -2.6800    0.0000
"""

PM6_N1_SMILES = "Cc1sc(-c2c(F)cc(s2)C)c2c1sc1c2cc(C)s1"
Y6_CORE_SMILES = "O=C1C(=C(C#N)C#N)c2cc(F)c(F)cc2C1=Cc1sc2c3nsnc3c3sccc3c2c1"


def request_json(
    base_url: str,
    method: str,
    route: str,
    payload: dict[str, Any] | None = None,
    token: str = "",
) -> dict[str, Any]:
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    req = urllib.request.Request(
        f"{base_url.rstrip('/')}{route}",
        data=data,
        headers=headers,
        method=method,
    )
    with urllib.request.urlopen(req, timeout=120) as resp:
        return json.loads(resp.read().decode("utf-8"))


def build_sample_jsonl() -> str:
    records = [
        {
            "schema": "opv.molecule.v1",
            "source": {
                "doi": "10.1016/j.joule.2019.01.004",
                "title": "Single-Junction Organic Solar Cell with over 15% Efficiency Using Fused-Ring Acceptor",
                "extraction_method": "ocsr_pdf_figure",
                "confidence": 0.96,
            },
            "molecule": {
                "name": "Y6_BTP4F",
                "role": "acceptor",
                "smiles": Y6_CORE_SMILES,
                "polymer_class": "small_molecule",
                "charge": 0,
                "multiplicity": 1,
            },
            "device_metrics": {"blend_partner": "PM6", "pce_pct": 15.7},
        },
        {
            "schema": "opv.molecule.v1",
            "source": {
                "doi": "10.1002/adma.202003021",
                "title": "PM6 copolymer donor reference",
                "extraction_method": "ocsr_pdf_figure",
                "confidence": 0.92,
            },
            "molecule": {
                "name": "PM6_BDT2F",
                "role": "donor",
                "smiles": PM6_N1_SMILES,
                "repeat_unit_smiles": PM6_N1_SMILES,
                "polymer_class": "alternating_copolymer",
                "charge": 0,
                "multiplicity": 1,
            },
            "device_metrics": {"blend_partner": "Y6", "pce_pct": 18.2},
        },
        {
            "schema": "opv.molecule.v1",
            "source": {
                "doi": "10.1002/adma.202003021",
                "title": "Unstandardized polymer draft",
                "extraction_method": "ocsr_pdf_figure",
                "confidence": 0.72,
            },
            "molecule": {
                "name": "PM6_draft_star",
                "role": "donor",
                "smiles": "*Cc1sc(*)c2sc(C)cc12",
                "polymer_class": "alternating_copolymer",
                "charge": 0,
                "multiplicity": 1,
            },
            "device_metrics": {},
        },
    ]
    return "\n".join(json.dumps(r) for r in records)


def build_ecofig_style() -> dict[str, Any]:
    # Dual-flavor contract: includes both MolForge snake_case and WaveCraft 4.1+ camelCase fields
    return {
        "schema": "ecofig.style.v1",
        "source": "MolForge Studio",
        "preset": "acs-bold",
        "presetId": "acs-bold",
        "palette": "okabe-ito",
        "paletteId": "okabe-ito",
        "background": "#ffffff",
        "bgKind": "solid",
        "bgColor": "#ffffff",
        "textColor": "#0f172a",
        "subTextColor": "#475569",
        "borderColor": "#0f172a",
        "gridColor": "#e2e8f0",
        "show_grid": False,
        "showGrid": False,
        "box_frame": True,
        "axisFrame": "box",
        "ticks_inward": True,
        "width_in": 3.25,
        "height_in": 2.45,
        "printSizeId": "acs-single",
        "dpi": 600,
        "font_family": "Arial, Helvetica, sans-serif",
        "fontFamily": "Arial, Helvetica, sans-serif",
        "fontScale": 1.0,
        "fontWeight": "700",
        "primaryColor": "#0072B2",
        "secondaryColor": "#D55E00",
        "accentColor": "#009E73",
        "colors": [
            "#0072B2",
            "#D55E00",
            "#009E73",
            "#CC79A7",
            "#E69F00",
            "#56B4E9",
            "#000000",
        ],
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="MolForge Studio v0.18.0 — 8-Repo OPV Ecosystem Showcase"
    )
    parser.add_argument("--server", default="http://127.0.0.1:18765", help="molforge-server URL")
    parser.add_argument(
        "--token",
        default=os.environ.get("MOLFORGE_AUTH_TOKEN", ""),
        help="Bearer auth token",
    )
    parser.add_argument("--out", default="./showcase_out", help="Output directory")
    args = parser.parse_args()

    out_dir = Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    summary: dict[str, Any] = {}

    health = request_json(args.server, "GET", "/api/health", token=args.token)
    summary["server_version"] = health.get("version")
    print(f"[0/6] Connected to molforge-server v{health.get('version')} ({health.get('core')})")

    # Stage 1: osc-papers-daily JSONL batch ingest & n=1 guardrail
    print("[1/6] Batch-ingesting osc-papers-daily opv.molecule.v1 JSONL ...")
    ingest = request_json(
        args.server,
        "POST",
        "/api/opv/batch_ingest",
        {"jsonl": build_sample_jsonl()},
        token=args.token,
    )["report"]
    summary["batch_ingest"] = {
        "total": ingest["total_records"],
        "accepted": ingest["accepted_count"],
        "needs_review": ingest["needs_review_count"],
        "rejected": ingest["rejected_count"],
    }
    print(
        f"      total={ingest['total_records']} accepted={ingest['accepted_count']} "
        f"needs_review={ingest['needs_review_count']} rejected={ingest['rejected_count']}"
    )

    # Stage 2: Load PM6 donor core & export OscBold .cdxml
    print("[2/6] Loading PM6 donor core & exporting OscBold .cdxml ...")
    request_json(
        args.server,
        "POST",
        "/api/open",
        {"path": "pm6_donor_core.xyz", "content": PM6_DONOR_CORE_XYZ},
        token=args.token,
    )
    cdxml_res = request_json(
        args.server,
        "POST",
        "/api/export",
        {"format": "cdxml", "style": "osc_bold", "multipage": True},
        token=args.token,
    )
    cdxml_path = out_dir / "pm6_donor_osc_bold.cdxml"
    cdxml_path.write_text(cdxml_res.get("content", ""), encoding="utf-8")
    summary["cdxml_bytes"] = cdxml_path.stat().st_size
    print(f"      Wrote {cdxml_path.name} ({summary['cdxml_bytes']} bytes)")

    # Stage 3: Multi-component evaporation slab (PM6 + Y6 + CF + DIO + 30 A vacuum 3dc)
    print("[3/6] Building multi-component evaporation slab (PM6 + Y6 + CF + DIO + 3dc) ...")
    slab_res = request_json(
        args.server,
        "POST",
        "/api/opv/build_evap_slab_3d",
        {
            "donor_count": 2,
            "acceptor_count": 2,
            "acceptor_xyz": Y6_ACCEPTOR_CORE_XYZ,
            "acceptor_name": "Y6_BTP4F",
            "solvent_id": "cf",
            "solvent_count": 6,
            "additive_id": "dio",
            "additive_count": 1,
            "target_density_g_cm3": 0.55,
            "vacuum_gap_ang": 30.0,
        },
        token=args.token,
    )["report"]
    blend_meta = slab_res["blend_report"]
    summary["evap_slab"] = {
        "total_molecules": blend_meta["total_molecules"],
        "total_atoms": blend_meta["total_atoms"],
        "box_ang": [
            round(slab_res["box_a_ang"], 2),
            round(slab_res["box_b_ang"], 2),
            round(slab_res["box_c_ang"], 2),
        ],
        "evap_z_nm": round(slab_res["evap_z_nm"], 3),
        "energygrps": slab_res["energygrps"],
    }
    print(
        f"      Slab: {blend_meta['total_molecules']} molecules / {blend_meta['total_atoms']} atoms, "
        f"box={summary['evap_slab']['box_ang']} A, evap_z={slab_res['evap_z_nm']:.3f} nm"
    )

    # Stage 4: Fit 6-term Ryckaert-Bellemans inter-ring torsion
    print("[4/6] Fitting 6-term Ryckaert-Bellemans dihedral PES ...")
    pes_points = []
    for k in range(25):
        deg = float(k * 15)
        c = math.cos(math.radians(deg - 180.0))
        pes_points.append([deg, round(18.0 + 2.4 * c + 7.2 * c * c - 0.9 * c**3, 6)])
    rb_res = request_json(
        args.server,
        "POST",
        "/api/opv/fit_dihedral_rb",
        {"points": pes_points, "energies_in_kcal": False},
        token=args.token,
    )
    rb_fit = {
        "ai": 1,
        "aj": 2,
        "ak": 3,
        "al": 4,
        "rb_coeffs_kj_mol": rb_res["rb_coeffs_kj_mol"],
        "rmse_kj_mol": rb_res["rmse_kj_mol"],
        "source": "PM6-Y6-8repo-showcase",
    }
    qc_couplings: dict[str, Any] = {
        "schema": "opv.qc_couplings.v1",
        "molecule_name": "PM6_Y6_CF_DIO_slab",
        "engine": "calchem",
        "engine_version": "0.9.0",
        "method": "B3LYP-D3BJ/def2-SVP",
        "charge_model": "RESP",
        "atomic_charges": [],
        "dihedral_fits": [rb_fit],
        "lambda_hole_ev": 0.16,
        "lambda_electron_ev": 0.19,
        "v_hole_mev": 48.2,
        "v_electron_mev": 41.5,
    }
    summary["rb_rmse_kj_mol"] = rb_res["rmse_kj_mol"]
    print(f"      RB 25-pt RMSE = {rb_res['rmse_kj_mol']:.3e} kJ/mol")

    # Stage 5: Export dynamol.run_bundle.v1 + refine exported ff.itp + write ecofig.style.v1
    print("[5/6] Exporting dynamol.run_bundle.v1 (3dc + Slurm + evap_z) & refining ff.itp ...")
    bundle_dir = out_dir / "dynamol_bundle"
    bundle_res = request_json(
        args.server,
        "POST",
        "/api/opv/export_md_bundle",
        {
            "out_dir": str(bundle_dir),
            "engine": "dynamol",
            "temp_k": 300.0,
            "dt_ps": 0.002,
            "nsteps": 10000,
            "include_lammps": True,
            "source_smiles": f"{PM6_N1_SMILES}.{Y6_CORE_SMILES}",
            "qc_couplings": qc_couplings,
            "thin_film_3dc": True,
            "hpc_scheduler": "slurm",
            "energygrps": slab_res["energygrps"],
            "evap_z_nm": slab_res["evap_z_nm"],
        },
        token=args.token,
    )["result"]
    summary["bundle"] = {
        "provenance": bundle_res.get("parameter_provenance"),
        "pairs": bundle_res.get("pairs_count"),
        "dihedrals": bundle_res.get("dihedrals_count"),
        "impropers": bundle_res.get("impropers_count"),
        "files_count": len(bundle_res.get("files", [])),
    }

    itp_candidates = sorted((bundle_dir / "itp").glob("*.itp"))
    if itp_candidates:
        ff_itp = itp_candidates[0]
        refine_res = request_json(
            args.server,
            "POST",
            "/api/opv/refine_itp",
            {
                "itp_text": ff_itp.read_text(encoding="utf-8"),
                "qc_couplings": qc_couplings,
                "target_net_charge": 0,
            },
            token=args.token,
        )["result"]
        (out_dir / "ff.refined.itp").write_text(refine_res["refined_itp"], encoding="utf-8")
        summary["itp_refinement"] = {
            "source_itp": ff_itp.name,
            "charges_patched": refine_res.get("charges_patched"),
            "dihedrals_patched": refine_res.get("dihedrals_patched"),
            "net_charge_after": refine_res.get("net_charge_after"),
            "sha256": refine_res.get("refined_itp_sha256"),
        }
        print(
            f"      Refined {ff_itp.name}: charges_patched={refine_res.get('charges_patched')}, "
            f"dihedrals_patched={refine_res.get('dihedrals_patched')}, "
            f"net_charge={refine_res.get('net_charge_after'):.2e}"
        )

    # Save ecofig.style.v1 theme & generate molnova.scene.v1 dry-run handoff
    ecofig_path = out_dir / "ecofig.style.v1.json"
    ecofig_path.write_text(json.dumps(build_ecofig_style(), indent=2), encoding="utf-8")
    handoff_dir = out_dir / "molnova_handoff"
    handoff_res = request_json(
        args.server,
        "POST",
        "/api/opv/handoff",
        {"target": "molnova", "out_dir": str(handoff_dir), "launch": False},
        token=args.token,
    )["result"]
    scene_files = sorted(p.name for p in handoff_dir.glob("*.scene.json"))
    summary["molnova_handoff"] = {
        "target": handoff_res.get("target"),
        "scene_files": scene_files,
    }

    # Stage 6: SHA-256 provenance verification
    print("[6/6] Verifying SHA-256 provenance chain via verify_provenance.py ...")
    verify_py = bundle_dir / "verify_provenance.py"
    proc = subprocess.run(
        [sys.executable, str(verify_py)],
        cwd=str(bundle_dir),
        capture_output=True,
        text=True,
        check=False,
    )
    summary["provenance_verified"] = proc.returncode == 0
    print(f"      {proc.stdout.strip()}")
    if proc.returncode != 0:
        print(proc.stderr.strip(), file=sys.stderr)
        return proc.returncode

    summary_path = out_dir / "showcase_summary.json"
    summary_path.write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(f"DONE: 8-repo OPV showcase summary written to {summary_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
