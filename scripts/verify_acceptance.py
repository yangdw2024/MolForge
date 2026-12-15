#!/usr/bin/env python3
"""
MolForge Automated Live Acceptance Verification Script
======================================================
Cross-platform (Windows / Linux / macOS), stdlib-only, zero hardcoded local paths.

Verifies:
  1. Rust core unit tests + 54-molecule chemistry correctness regression suite
  2. Rust workspace clippy (`-D warnings`)
  3. Desktop TypeScript typecheck + Vitest contract/unit tests
  4. Live `molforge-server` HTTP end-to-end checks on an ephemeral localhost port:
     - `/api/health`
     - `/api/chemistry/validate` (valence, spin parity, aromaticity, 2D<->3D sync)
     - `/api/provenance/export` + `/api/provenance/validate` (`molforge.provenance.v1`)
     - `/api/engines/diagnose` (honest PASS / SKIPPED status for Gaussian, ORCA, GROMACS, Multiwfn, xTB, CalChem)
  5. Outputs a structured JSON acceptance report honestly distinguishing verified vs. engine-dependent capabilities.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

if hasattr(sys.stdout, "reconfigure"):
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

REPO_ROOT = Path(__file__).resolve().parent.parent


def run_cmd(cmd: list[str], cwd: Path, timeout: int = 300) -> dict[str, Any]:
    t0 = time.perf_counter()
    try:
        proc = subprocess.run(
            cmd,
            cwd=str(cwd),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            shell=(os.name == "nt" and cmd[0] in ("npm", "npx")),
        )
        return {
            "ok": proc.returncode == 0,
            "exit_code": proc.returncode,
            "elapsed_s": round(time.perf_counter() - t0, 2),
            "stdout_tail": "\n".join(proc.stdout.splitlines()[-15:]),
            "stderr_tail": "\n".join(proc.stderr.splitlines()[-15:]),
        }
    except Exception as exc:
        return {
            "ok": False,
            "exit_code": -1,
            "elapsed_s": round(time.perf_counter() - t0, 2),
            "error": str(exc),
        }


def find_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def http_json(
    url: str,
    payload: dict[str, Any] | None = None,
    timeout: int = 15,
    auth_token: str | None = None,
) -> dict[str, Any]:
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    headers: dict[str, str] = {"Content-Type": "application/json"} if data is not None else {}
    if auth_token:
        headers["Authorization"] = f"Bearer {auth_token}"
    req = urllib.request.Request(url, data=data, headers=headers, method="POST" if data is not None else "GET")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def run_live_server_checks(server_bin: Path) -> dict[str, Any]:
    import secrets

    port = find_free_port()
    base = f"http://127.0.0.1:{port}"
    token = secrets.token_hex(32)
    env = os.environ.copy()
    env["MOLFORGE_PORT"] = str(port)
    env["MOLFORGE_AUTH_TOKEN"] = token
    proc = subprocess.Popen(
        [str(server_bin)],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    results: dict[str, Any] = {"ok": False, "port": port, "checks": {}}
    try:
        # Wait for health endpoint
        ready = False
        for _ in range(40):
            try:
                h = http_json(f"{base}/api/health", timeout=2)
                if h.get("status") == "ok" or h.get("ok"):
                    ready = True
                    results["checks"]["health"] = {"ok": True, "payload": h}
                    break
            except Exception:
                time.sleep(0.25)
        if not ready:
            results["error"] = "molforge-server failed to respond to /api/health within 10s"
            return results

        # 1. Chemistry validation on active preset molecule
        chem = http_json(f"{base}/api/chemistry/validate", {}, auth_token=token)
        chem_ok = bool(chem.get("ok") and chem.get("validation", {}).get("valid") and chem.get("sync_2d_3d", {}).get("consistent"))
        results["checks"]["chemistry_validate"] = {"ok": chem_ok, "valid": chem.get("validation", {}).get("valid")}

        # 2. Core-First 3D orientation
        ori = http_json(f"{base}/api/geometry/orient", {}, auth_token=token)
        ori_ok = bool(ori.get("ok") and ori.get("orientation", {}).get("rotation_3x3"))
        results["checks"]["geometry_orient"] = {
            "ok": ori_ok,
            "axis_used": ori.get("orientation", {}).get("axis_used"),
        }

        # 3. Generate Gaussian GJF input
        gjf_res = http_json(
            f"{base}/api/qc/export_input",
            {"format": "gjf", "method": "B3LYP", "basis": "6-31G(d)", "optimize": True},
            auth_token=token,
        )
        gjf_txt = gjf_res.get("content", "") or gjf_res.get("text", "")
        results["checks"]["qc_input_generation"] = {
            "ok": bool(gjf_res.get("ok") and "B3LYP" in gjf_txt and "6-31G(d)" in gjf_txt),
            "bytes": len(gjf_txt),
        }

        # 4. Run built-in zero-dependency QC engine (Tight-Binding SCF / HOMO-LUMO gap)
        tb = http_json(f"{base}/api/qc/tight_binding", {}, auth_token=token)
        tb_gap = tb.get("gap_ev") if tb.get("gap_ev") is not None else tb.get("result", {}).get("gap_ev")
        tb_ok = bool(tb_gap is not None and float(tb_gap) > 0.0)
        results["checks"]["builtin_qc_tight_binding"] = {
            "ok": tb_ok,
            "gap_ev": tb_gap,
        }

        # 5. Provenance Bundle export + validation round-trip
        with tempfile.TemporaryDirectory(prefix="molforge_accept_") as tmpdir:
            prov_exp = http_json(
                f"{base}/api/provenance/export",
                {
                    "engine_name": "molforge-core",
                    "method": "tight-binding",
                    "output_dir": tmpdir,
                },
                auth_token=token,
            )
            bundle = prov_exp.get("bundle", {})
            prov_val = http_json(f"{base}/api/provenance/validate", {"bundle": bundle}, auth_token=token)
            manifest_exists = bool(prov_exp.get("manifest_path") and Path(prov_exp["manifest_path"]).is_file())
            results["checks"]["provenance_bundle"] = {
                "ok": bool(prov_exp.get("ok") and prov_val.get("valid") and manifest_exists),
                "schema_version": prov_val.get("schema_version"),
                "errors": prov_val.get("errors", []),
            }

        # 6. External engine auto-detection & honest capability matrix
        diag = http_json(f"{base}/api/engines/diagnose", auth_token=token)
        engines = diag.get("diagnostics", [])
        engine_matrix = {
            e["id"]: {
                "status": "PASS" if e.get("available") else "SKIPPED (not installed on host)",
                "version": e.get("detected_version"),
            }
            for e in engines
        }
        results["checks"]["engine_diagnostics"] = {
            "ok": bool(diag.get("ok") and len(engines) >= 5),
            "engine_matrix": engine_matrix,
        }

        results["ok"] = all(c.get("ok") for c in results["checks"].values())
        return results
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


def main() -> int:
    parser = argparse.ArgumentParser(description="MolForge automated acceptance verification")
    parser.add_argument("--skip-desktop", action="store_true", help="Skip desktop npm typecheck/test")
    parser.add_argument("--skip-live-server", action="store_true", help="Skip live HTTP server checks")
    parser.add_argument("--report", type=str, default="", help="Optional JSON output path")
    args = parser.parse_args()

    report: dict[str, Any] = {
        "platform": platform.platform(),
        "python": platform.python_version(),
        "stages": {},
    }

    core_dir = REPO_ROOT / "molforge-core"
    report["stages"]["rust_tests"] = run_cmd(["cargo", "test", "--workspace"], core_dir)
    report["stages"]["rust_clippy"] = run_cmd(
        ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
        core_dir,
    )

    if not args.skip_desktop:
        desktop_dir = REPO_ROOT / "desktop"
        report["stages"]["desktop_typecheck"] = run_cmd(["npm", "run", "typecheck"], desktop_dir)
        report["stages"]["desktop_tests"] = run_cmd(["npm", "test"], desktop_dir)

    if not args.skip_live_server:
        build_res = run_cmd(["cargo", "build", "-p", "molforge-server"], core_dir)
        report["stages"]["server_build"] = build_res
        if build_res["ok"]:
            exe_name = "molforge-server.exe" if os.name == "nt" else "molforge-server"
            server_bin = core_dir / "target" / "debug" / exe_name
            report["stages"]["live_server_e2e"] = run_live_server_checks(server_bin)

    all_ok = all(stage.get("ok", False) for stage in report["stages"].values())
    report["overall_status"] = "PASS" if all_ok else "FAIL"

    out_text = json.dumps(report, indent=2, ensure_ascii=False)
    if args.report:
        Path(args.report).write_text(out_text, encoding="utf-8")
    print(json.dumps(report, indent=2, ensure_ascii=True))
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
