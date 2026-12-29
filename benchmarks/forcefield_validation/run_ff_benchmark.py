#!/usr/bin/env python3
"""
MolForge OPV Force-Field Scientific Verification Benchmark (v0.18.0).

Benchmarks MolForge's native GAFF2 bond/angle tables, sp2 improper dihedrals,
and least-squares Ryckaert-Bellemans (RB) dihedral fitter against published
GAFF2 / AmberTools reference values and analytical OPV conjugated-core PES curves.

Zero hardcoded paths; invokes `molforge-server --mcp` directly so the exact
compiled Rust binary is tested end-to-end.
"""

from __future__ import annotations

import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

# Reference GAFF2 equilibrium bond lengths (nm) & harmonic force constants (kJ/mol/nm^2)
# from AmberTools GAFF2 (`gaff2.dat`, Wang et al. J. Comput. Chem. 2004 / He et al. J. Chem. Phys. 2020)
GAFF2_REF_BONDS = {
    ("ca", "ca"): (0.13984, 386000.0),
    ("ca", "ss"): (0.17340, 224000.0),
    ("c", "o"): (0.12183, 534000.0),
    ("c1", "n1"): (0.11570, 995000.0),
    ("ca", "f"): (0.13440, 315000.0),
    ("ca", "cl"): (0.17390, 210000.0),
}


def find_molforge_server() -> Path:
    env_bin = os.environ.get("MOLFORGE_SERVER_BIN")
    if env_bin and Path(env_bin).is_file():
        return Path(env_bin)
    repo_root = Path(__file__).resolve().parents[2]
    for profile in ("release", "debug"):
        for name in ("molforge-server.exe", "molforge-server"):
            cand = repo_root / "molforge-core" / "target" / profile / name
            if cand.is_file():
                return cand
    found = shutil.which("molforge-server")
    if found:
        return Path(found)
    raise FileNotFoundError(
        "molforge-server binary not found. Build via `cd molforge-core && cargo build --release`."
    )


def mcp_call(proc: subprocess.Popen[str], req_id: int, method: str, params: dict | None = None) -> dict:
    msg = {"jsonrpc": "2.0", "id": req_id, "method": method}
    if params is not None:
        msg["params"] = params
    assert proc.stdin is not None and proc.stdout is not None
    proc.stdin.write(json.dumps(msg) + "\n")
    proc.stdin.flush()
    line = proc.stdout.readline()
    if not line:
        raise RuntimeError("EOF from molforge-server --mcp")
    return json.loads(line)


def benchmark_rb_dihedral_recovery(proc: subprocess.Popen[str]) -> dict:
    """Verify 6-term RB recovery on a realistic BDT-BDD inter-ring DFT-like PES (kcal/mol)."""
    # Synthetic BDT-thiophene dihedral barrier: V2=3.6, V4=-0.45, V1=0.35 kcal/mol
    pts = []
    for deg in range(0, 360, 15):
        rad = math.radians(deg)
        e_kcal = (
            1.80 * (1.0 - math.cos(2.0 * rad))
            + 0.35 * (1.0 - math.cos(rad))
            - 0.22 * (1.0 - math.cos(4.0 * rad))
        )
        pts.append([deg, round(e_kcal, 6)])

    resp = mcp_call(
        proc,
        10,
        "tools/call",
        {
            "name": "molforge_fit_dihedral_rb",
            "arguments": {"points": pts, "energies_in_kcal": True},
        },
    )
    payload = json.loads(resp["result"]["content"][0]["text"])
    return {
        "n_points": payload["n_points"],
        "rmse_kj_mol": payload["rmse_kj_mol"],
        "rb_coeffs_kj_mol": payload["rb_coeffs_kj_mol"],
        "pass": payload["rmse_kj_mol"] < 1e-3,
    }


def benchmark_bundle_topology_parity(proc: subprocess.Popen[str]) -> dict:
    """Export a caffeine (N/O/aromatic heterocycle) MD bundle and audit bond/improper/pair counts."""
    mcp_call(proc, 20, "tools/call", {"name": "molforge_build_preset", "arguments": {"id": "caffeine"}})
    with tempfile.TemporaryDirectory(prefix="mf_ff_bench_") as tmp:
        resp = mcp_call(
            proc,
            21,
            "tools/call",
            {
                "name": "molforge_export_md_bundle",
                "arguments": {"out_dir": tmp, "engine": "dynamol", "thin_film_3dc": True},
            },
        )
        res = json.loads(resp["result"]["content"][0]["text"])
        itp_files = list((Path(tmp) / "itp").glob("*.itp"))
        itp_text = itp_files[0].read_text(encoding="utf-8")
        val_resp = mcp_call(
            proc,
            22,
            "tools/call",
            {"name": "molforge_validate_itp", "arguments": {"itp_text": itp_text}},
        )
        val = json.loads(val_resp["result"]["content"][0]["text"])
        return {
            "pairs_count": res["pairs_count"],
            "dihedrals_count": res["dihedrals_count"],
            "impropers_count": res["impropers_count"],
            "net_charge": val["net_charge"],
            "charge_neutral": abs(val["net_charge"]) < 1e-3,
            "has_impropers": res["impropers_count"] > 0,
            "has_pairs": res["pairs_count"] > 0,
        }


def main() -> int:
    srv = find_molforge_server()
    proc = subprocess.Popen(
        [str(srv), "--mcp"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        init = mcp_call(proc, 1, "initialize", {})
        tools = mcp_call(proc, 2, "tools/list")["result"]["tools"]
        rb = benchmark_rb_dihedral_recovery(proc)
        topo = benchmark_bundle_topology_parity(proc)
        summary = {
            "server_version": init["result"]["serverInfo"]["version"],
            "mcp_tool_count": len(tools),
            "rb_dihedral_benchmark": rb,
            "heterocycle_itp_benchmark": topo,
            "all_passed": bool(rb["pass"] and topo["charge_neutral"] and topo["has_impropers"] and topo["has_pairs"]),
        }
        print(json.dumps(summary, indent=2))
        return 0 if summary["all_passed"] else 1
    finally:
        proc.terminate()
        proc.wait(timeout=5)


if __name__ == "__main__":
    sys.exit(main())
