#!/usr/bin/env python3
"""Synchronize (or verify) the unified strict v0.x version across all MolForge
Studio distribution manifests.

Usage:
  python scripts/ci/sync_versions.py 0.26.0   # write the target version everywhere
  python scripts/ci/sync_versions.py --check  # fail on mismatch or >= 1.0.0
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]

CARGO_TOML = ROOT / "molforge-core" / "Cargo.toml"
DESKTOP_PKG = ROOT / "desktop" / "package.json"
NPM_PKG = ROOT / "npm" / "package.json"
PYPI_TOML = ROOT / "pypi" / "pyproject.toml"
CITATION_CFF = ROOT / "CITATION.cff"
CARGO_LOCK = ROOT / "molforge-core" / "Cargo.lock"
PACKAGE_LOCK = ROOT / "desktop" / "package-lock.json"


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


def validate_version(ver: str) -> None:
    m = re.match(r"^(\d+)\.(\d+)\.(\d+)(?:[-+].+)?$", ver)
    if not m:
        raise ValueError(f"invalid SemVer '{ver}'")
    if int(m.group(1)) >= 1:
        raise ValueError(f"version '{ver}' violates strict v0.x pre-1.0 rule!")


def replace_once(path: pathlib.Path, pattern: str, replacement: str) -> None:
    text = path.read_text(encoding="utf-8")
    new_text, n = re.subn(pattern, replacement, text, count=1)
    if n != 1:
        raise ValueError(f"expected exactly one match in {path}, found {n}")
    path.write_text(new_text, encoding="utf-8")


def write_cargo_workspace(ver: str) -> None:
    replace_once(CARGO_TOML, r'(?m)^version\s*=\s*"[^"]+"', f'version = "{ver}"')


def write_pyproject(ver: str) -> None:
    replace_once(PYPI_TOML, r'(?m)^version\s*=\s*"[^"]+"', f'version = "{ver}"')


def write_citation(ver: str) -> None:
    replace_once(CITATION_CFF, r'(?m)^version:\s*"[^"]+"', f'version: "{ver}"')


def write_package_json(path: pathlib.Path, ver: str) -> None:
    replace_once(path, r'"version"\s*:\s*"[^"]+"', f'"version": "{ver}"')


def write_cargo_lock(old: str, new: str) -> None:
    lines = CARGO_LOCK.read_text(encoding="utf-8").splitlines()
    out: list[str] = []
    bump_next = False
    for line in lines:
        if re.match(r'^\s*name\s*=\s*"(molforge-core|molforge-server)"\s*$', line):
            bump_next = True
            out.append(line)
            continue
        if bump_next and re.match(r'^\s*version\s*=\s*"[^"]+"\s*$', line):
            assert line.strip() == f'version = "{old}"', f"unexpected lock version line: {line!r}"
            out.append(f'version = "{new}"')
            bump_next = False
            continue
        bump_next = False
        out.append(line)
    CARGO_LOCK.write_text("\n".join(out) + "\n", encoding="utf-8")


def write_package_lock(old: str, new: str) -> None:
    text = PACKAGE_LOCK.read_text(encoding="utf-8")
    pattern = rf'"version"\s*:\s*"{re.escape(old)}"'
    # Only the two root entries (top-level `version` and `packages[""]`) carry
    # the project version. A transitive dependency may coincidentally share the
    # same SemVer (e.g. `scheduler@0.28.0`), so cap the replacement at 2.
    new_text, n = re.subn(pattern, f'"version": "{new}"', text, count=2)
    if n != 2:
        raise ValueError(f"expected exactly 2 root version entries in {PACKAGE_LOCK}, found {n}")
    PACKAGE_LOCK.write_text(new_text, encoding="utf-8")


def apply_version(ver: str) -> None:
    validate_version(ver)
    old = read_cargo_version(CARGO_TOML)
    write_cargo_workspace(ver)
    write_pyproject(ver)
    write_citation(ver)
    write_package_json(DESKTOP_PKG, ver)
    write_package_json(NPM_PKG, ver)
    write_cargo_lock(old, ver)
    write_package_lock(old, ver)
    print(f"VERSION SYNC: all manifests + lockfiles updated to {ver}")


def check() -> int:
    manifests = {
        "molforge-core/Cargo.toml": read_cargo_version(CARGO_TOML),
        "desktop/package.json": read_json_version(DESKTOP_PKG),
        "npm/package.json": read_json_version(NPM_PKG),
        "pypi/pyproject.toml": read_cargo_version(PYPI_TOML),
        "CITATION.cff": read_cff_version(CITATION_CFF),
    }

    versions = set(manifests.values())
    if len(versions) != 1:
        print("VERSION SYNC FAILED: manifest versions disagree:")
        for k, v in manifests.items():
            print(f"  {k}: {v}")
        return 1

    ver = next(iter(versions))
    try:
        validate_version(ver)
    except ValueError as exc:
        print(f"VERSION SYNC FAILED: {exc}")
        return 1

    print(f"VERSION SYNC OK: all {len(manifests)} manifests == {ver} (strict v0.x verified)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Sync or check MolForge Studio manifest versions")
    parser.add_argument("version", nargs="?", help="Target version to write (e.g. 0.26.0)")
    parser.add_argument("--check", action="store_true", help="Exit non-zero on mismatch or >= 1.0.0")
    args = parser.parse_args()

    if args.version:
        if args.check:
            parser.error("provide either a version or --check, not both")
        try:
            apply_version(args.version)
        except ValueError as exc:
            print(f"VERSION SYNC FAILED: {exc}")
            return 1
        return 0

    return check()


if __name__ == "__main__":
    sys.exit(main())
