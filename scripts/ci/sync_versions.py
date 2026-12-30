#!/usr/bin/env python3
"""Verify all MolForge Studio distribution manifests share the same strict v0.x version."""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]


def read_cargo_version(path: pathlib.Path) -> str:
    m = re.search(r'^\s*version\s*=\s*"([^"]+)"', path.read_text(encoding="utf-8"), re.M)
    if not m:
        raise ValueError(f"version not found in {path}")
    return m.group(1)


def read_json_version(path: pathlib.Path) -> str:
    data = json.loads(path.read_text(encoding="utf-8"))
    ver = data.get("version")
    if not isinstance(ver, str):
        raise ValueError(f"version not found in {path}")
    return ver


def read_cff_version(path: pathlib.Path) -> str:
    m = re.search(r'^version:\s*"([^"]+)"', path.read_text(encoding="utf-8"), re.M)
    if not m:
        raise ValueError(f"version not found in {path}")
    return m.group(1)


def main() -> int:
    parser = argparse.ArgumentParser(description="Check version sync across MolForge Studio manifests")
    parser.add_argument("--check", action="store_true", help="Exit non-zero on mismatch or >= 1.0.0")
    parser.parse_args()

    manifests = {
        "molforge-core/Cargo.toml": read_cargo_version(ROOT / "molforge-core" / "Cargo.toml"),
        "desktop/package.json": read_json_version(ROOT / "desktop" / "package.json"),
        "npm/package.json": read_json_version(ROOT / "npm" / "package.json"),
        "pypi/pyproject.toml": read_cargo_version(ROOT / "pypi" / "pyproject.toml"),
        "CITATION.cff": read_cff_version(ROOT / "CITATION.cff"),
    }

    versions = set(manifests.values())
    if len(versions) != 1:
        print("VERSION SYNC FAILED: manifest versions disagree:")
        for k, v in manifests.items():
            print(f"  {k}: {v}")
        return 1

    ver = next(iter(versions))
    m = re.match(r"^(\d+)\.(\d+)\.(\d+)(?:[-+].+)?$", ver)
    if not m:
        print(f"VERSION SYNC FAILED: invalid SemVer '{ver}'")
        return 1
    if int(m.group(1)) >= 1:
        print(f"VERSION SYNC FAILED: version '{ver}' violates strict v0.x pre-1.0 rule!")
        return 1

    print(f"VERSION SYNC OK: all {len(manifests)} manifests == {ver} (strict v0.x verified)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
