#!/usr/bin/env python3
"""Fast (<2s) P2 static architecture & hygiene ratchet gate for MolForge Studio."""

from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
RUST_CRATES = ROOT / "molforge-core" / "crates"

# Frozen legacy allowlist for `.expect(` in main.rs server bind (monotonic: may only shrink).
LEGACY_EXPECT_ALLOWLIST = {
    "molforge-core/crates/molforge-core/src/elements.rs": 1,
    "molforge-core/crates/molforge-core/src/workflow.rs": 1,
    "molforge-core/crates/molforge-server/src/main.rs": 1,
    "molforge-core/crates/molforge-server/src/state.rs": 1,
}

HARDCODED_PATH_RE = re.compile(
    r"(?:[A-Za-z]:\\(?:YDW|Users)\\|/(?:Users|home)/[A-Za-z0-9._-]+/)"
)
BROAD_ALLOW_RE = re.compile(r"#!\[allow\((?:warnings|clippy::all)\)\]")
NAN_UNSAFE_SORT_RE = re.compile(r"partial_cmp\([^)]*\)\.unwrap_or\(")
PROD_PANIC_RE = re.compile(r"(?:\.unwrap\(\)|panic!\(|todo!\(|unimplemented!\()")


def strip_cfg_test(text: str) -> list[tuple[int, str]]:
    """Return (1-based line_no, line) for production code before #[cfg(test)]."""
    out: list[tuple[int, str]] = []
    for idx, line in enumerate(text.splitlines(), 1):
        if "#[cfg(test)]" in line:
            break
        out.append((idx, line))
    return out


def check_rust_gates() -> list[str]:
    violations: list[str] = []
    for rs in sorted(RUST_CRATES.rglob("*.rs")):
        if "tests" in rs.parts or rs.name == "build.rs":
            continue
        rel = rs.relative_to(ROOT).as_posix()
        text = rs.read_text(encoding="utf-8", errors="ignore")
        prod_lines = strip_cfg_test(text)

        expect_hits = 0
        for idx, raw in prod_lines:
            stripped = raw.strip()
            if stripped.startswith("//"):
                continue
            if PROD_PANIC_RE.search(stripped):
                violations.append(f"[P2-ZERO-PROD-UNWRAP] {rel}:{idx}: {stripped}")
            if ".expect(" in stripped:
                expect_hits += 1
            if BROAD_ALLOW_RE.search(stripped):
                violations.append(f"[P2-NO-BROAD-ALLOW] {rel}:{idx}: {stripped}")
            if NAN_UNSAFE_SORT_RE.search(stripped):
                violations.append(f"[P2-NO-NAN-UNSAFE-SORT] {rel}:{idx}: {stripped}")

        allowed = LEGACY_EXPECT_ALLOWLIST.get(rel, 0)
        if expect_hits > allowed:
            violations.append(
                f"[P2-ZERO-PROD-UNWRAP] {rel}: found {expect_hits} .expect() calls (ratchet ceiling: {allowed})"
            )
        elif expect_hits < allowed:
            print(
                f"[RATCHET-CLEANUP] [P2-ZERO-PROD-UNWRAP] {rel} dropped to {expect_hits} .expect() (ceiling {allowed}); tighten allowlist."
            )
    return violations


def check_hygiene() -> list[str]:
    violations: list[str] = []
    scan_roots = [
        ROOT / "molforge-core" / "crates",
        ROOT / "desktop" / "src",
        ROOT / "scripts" / "ci",
    ]
    for base in scan_roots:
        if not base.exists():
            continue
        for p in sorted(base.rglob("*")):
            if not p.is_file() or p.suffix not in {".rs", ".ts", ".tsx", ".py"}:
                continue
            if p.resolve() == pathlib.Path(__file__).resolve():
                continue
            rel = p.relative_to(ROOT).as_posix()
            text = p.read_text(encoding="utf-8", errors="ignore")
            for idx, line in enumerate(text.splitlines(), 1):
                if HARDCODED_PATH_RE.search(line):
                    violations.append(
                        f"[P2-PUBLIC-REPO-HYGIENE] {rel}:{idx}: hardcoded local path detected"
                    )
    return violations


def check_pre_1_0_version() -> list[str]:
    violations: list[str] = []
    cargo = (ROOT / "molforge-core" / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'^\s*version\s*=\s*"(\d+)\.(\d+)\.(\d+)"', cargo, re.M)
    if not m:
        violations.append("[P2-STRICT-PRE-1-0-VERSION] Could not parse workspace version in molforge-core/Cargo.toml")
    elif int(m.group(1)) >= 1:
        violations.append(
            f"[P2-STRICT-PRE-1-0-VERSION] Workspace version {m.group(0)} violates strict v0.x pre-1.0 policy!"
        )
    return violations


def main() -> int:
    violations = []
    violations.extend(check_rust_gates())
    violations.extend(check_hygiene())
    violations.extend(check_pre_1_0_version())

    if violations:
        print(f"ARCHITECTURE GATE (P2) FAILED ({len(violations)} violations):")
        for v in violations:
            print("  -", v)
        return 1

    print("ARCHITECTURE GATE (P2) PASSED (0 violations)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
