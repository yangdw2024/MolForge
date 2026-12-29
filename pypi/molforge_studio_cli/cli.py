"""CLI launcher, MCP bridge, CDXML extractor, and auto-downloading core wrapper for MolForge Studio."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import shutil
import stat
import subprocess
import sys
import tarfile
import urllib.error
import urllib.request
import zipfile
from pathlib import Path
from typing import Any

__version__ = "0.18.0"
GITHUB_REPO = "yangdw2024/MolForge"
RELEASE_TAG = f"v{__version__}"
DEFAULT_SERVER_URL = "http://127.0.0.1:18765"


def _is_exec(path: Path | None) -> str | None:
    if path and path.is_file():
        return str(path.resolve())
    return None


def get_cache_dir() -> Path:
    """Return platform-appropriate local cache directory for prebuilt molforge-server."""
    if os.name == "nt":
        base = Path(os.environ.get("LOCALAPPDATA", Path.home() / "AppData" / "Local"))
        return base / "MolForge" / "cache" / RELEASE_TAG
    base = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache"))
    return base / "molforge" / RELEASE_TAG


def _platform_server_asset() -> tuple[str, str, str]:
    sys_name = platform.system().lower()
    mach = platform.machine().lower()
    if sys_name == "windows" and mach in {"amd64", "x86_64"}:
        return ("windows-x64", "zip", "molforge-server.exe")
    if sys_name == "linux" and mach in {"x86_64", "amd64"}:
        return ("linux-x64", "tar.gz", "molforge-server")
    if sys_name == "darwin" and mach in {"arm64", "aarch64", "x86_64"}:
        return ("macos-arm64", "tar.gz", "molforge-server")
    raise RuntimeError(
        f"Unsupported platform ({sys_name}/{mach}) for prebuilt molforge-server. "
        f"Check https://github.com/{GITHUB_REPO}/releases/tag/{RELEASE_TAG}"
    )


def find_studio_binary() -> str | None:
    """Locate MolForge Studio desktop executable on this machine."""
    explicit = os.environ.get("MOLFORGE_STUDIO_BIN", "").strip()
    if explicit:
        return _is_exec(Path(explicit))

    exe_name = "MolForge Studio.exe" if os.name == "nt" else "molforge-studio"
    candidates: list[Path] = []
    if os.name == "nt":
        local_app = Path(os.environ.get("LOCALAPPDATA", Path.home() / "AppData/Local"))
        candidates.extend(
            [
                local_app / "Programs" / "MolForge Studio" / exe_name,
                local_app / "MolForge" / "bin" / f"MolForge-Studio-{__version__}-win-x64-portable.exe",
            ]
        )
    cwd = Path.cwd()
    candidates.extend(
        [
            cwd / "desktop" / "release" / "win-unpacked" / exe_name,
            cwd / "release" / "win-unpacked" / exe_name,
        ]
    )
    for cand in candidates:
        found = _is_exec(cand)
        if found:
            return found

    return shutil.which(exe_name)


def find_server_binary() -> str | None:
    """Locate native Rust molforge-server binary on this machine (including local cache)."""
    explicit = os.environ.get("MOLFORGE_SERVER_BIN", "").strip()
    if explicit:
        return _is_exec(Path(explicit))

    exe_name = "molforge-server.exe" if os.name == "nt" else "molforge-server"
    cwd = Path.cwd()
    candidates = [
        cwd / "desktop" / "resources" / "core" / exe_name,
        cwd / "molforge-core" / "target" / "release" / exe_name,
        cwd / "target" / "release" / exe_name,
        get_cache_dir() / exe_name,
    ]
    if os.name == "nt":
        local_app = Path(os.environ.get("LOCALAPPDATA", Path.home() / "AppData/Local"))
        candidates.extend(
            [
                local_app / "Programs" / "MolForge Studio" / "resources" / "core" / exe_name,
                local_app / "MolForge" / "bin" / exe_name,
            ]
        )
    for cand in candidates:
        found = _is_exec(cand)
        if found:
            return found

    return shutil.which(exe_name)


def _download_bytes(url: str, timeout: float = 120.0) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": f"molforge-studio/{__version__}"})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read()


def _parse_sha256sums(sums_text: str, asset_name: str) -> str | None:
    for raw in sums_text.splitlines():
        parts = raw.strip().split()
        if len(parts) >= 2:
            digest = parts[0].lower()
            fname = Path(parts[-1].lstrip("*")).name
            if len(digest) == 64 and fname == asset_name:
                return digest
    return None


def ensure_server_binary(quiet: bool = False) -> str:
    """Return local molforge-server path, auto-downloading and SHA-256 verifying on first run."""
    existing = find_server_binary()
    if existing:
        return existing

    target, ext, bin_name = _platform_server_asset()
    asset_name = f"molforge-server-{RELEASE_TAG}-{target}.{ext}"
    base_url = f"https://github.com/{GITHUB_REPO}/releases/download/{RELEASE_TAG}"
    cache_dir = get_cache_dir()
    cache_dir.mkdir(parents=True, exist_ok=True)

    if not quiet:
        print(f"[molforge] Downloading {asset_name} from GitHub Releases {RELEASE_TAG} ...", file=sys.stderr)

    archive_bytes = _download_bytes(f"{base_url}/{asset_name}")
    sums_text = _download_bytes(f"{base_url}/SHA256SUMS.txt", timeout=30.0).decode("utf-8", errors="replace")
    expected = _parse_sha256sums(sums_text, asset_name)
    actual = hashlib.sha256(archive_bytes).hexdigest().lower()
    if not expected:
        raise RuntimeError(f"SHA256SUMS.txt missing entry for {asset_name}; refusing unverified binary.")
    if actual != expected:
        raise RuntimeError(f"SHA-256 mismatch for {asset_name}: expected {expected}, got {actual}")

    if not quiet:
        print(f"[molforge] SHA-256 verified ({actual[:12]}...). Caching in {cache_dir}", file=sys.stderr)

    archive_path = cache_dir / asset_name
    archive_path.write_bytes(archive_bytes)
    try:
        if ext == "zip":
            with zipfile.ZipFile(archive_path, "r") as zf:
                for member in zf.infolist():
                    dest = (cache_dir / Path(member.filename).name) if not member.is_dir() else None
                    if dest and dest.name == bin_name:
                        with zf.open(member) as src, dest.open("wb") as dst:
                            shutil.copyfileobj(src, dst)
        else:
            with tarfile.open(archive_path, "r:gz") as tf:
                for member in tf.getmembers():
                    if member.isfile() and Path(member.name).name == bin_name:
                        src = tf.extractfile(member)
                        if src is not None:
                            with src, (cache_dir / bin_name).open("wb") as dst:
                                shutil.copyfileobj(src, dst)
    finally:
        archive_path.unlink(missing_ok=True)

    bin_path = cache_dir / bin_name
    if os.name != "nt" and bin_path.is_file():
        bin_path.chmod(bin_path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    found = _is_exec(bin_path)
    if not found:
        raise RuntimeError(f"Archive {asset_name} did not contain {bin_name}")
    return found


def server_health(base_url: str = DEFAULT_SERVER_URL, timeout: float = 2.0) -> dict[str, Any] | None:
    """Query `/api/health` on a running molforge-server instance."""
    url = base_url.rstrip("/") + "/api/health"
    req = urllib.request.Request(url, headers={"User-Agent": f"molforge-studio/{__version__}"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except Exception:
        return None


def download_release_asset(
    dest_dir: Path | None = None,
    asset_name: str = f"MolForge-Studio-{__version__}-win-x64-portable.exe",
) -> Path:
    """Download an official release asset from GitHub Releases."""
    target_dir = dest_dir or (Path.home() / "AppData" / "Local" / "MolForge" / "bin")
    target_dir.mkdir(parents=True, exist_ok=True)
    out_path = target_dir / asset_name
    url = f"https://github.com/{GITHUB_REPO}/releases/download/{RELEASE_TAG}/{asset_name}"
    print(f"Downloading {url} -> {out_path} ...")
    req = urllib.request.Request(url, headers={"User-Agent": f"molforge-studio/{__version__}"})
    with urllib.request.urlopen(req, timeout=120) as resp, out_path.open("wb") as fh:
        shutil.copyfileobj(resp, fh)
    return out_path


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="molforge",
        description=f"MolForge Studio {__version__} launcher, MCP bridge & HTTP core helper",
    )
    parser.add_argument("--version", action="store_true", help="Print version and exit")
    parser.add_argument("--status", action="store_true", help="Show detected binaries, cache dir, and server health")
    parser.add_argument("--server", action="store_true", help="Launch native Rust molforge-server (auto-downloads if missing)")
    parser.add_argument("--mcp", action="store_true", help="Launch native stdio JSON-RPC 2.0 MCP Server (auto-downloads if missing)")
    parser.add_argument("--no-download", action="store_true", help="Disable automatic GitHub Release binary download")
    parser.add_argument("--download", action="store_true", help="Pre-download and SHA-256 verify molforge-server into local cache")
    parser.add_argument("--port", type=int, default=18765, help="Server port (when using --server)")
    parser.add_argument("--cdxml", default="", help="Extract canonical SMILES from a .cdxml file or directory")
    parser.add_argument("--out", default="", help="Output CSV path (used with --cdxml)")
    args, extra = parser.parse_known_args(argv)

    if args.version:
        print(f"molforge-studio {__version__}")
        return 0

    if args.cdxml:
        from .cdxml import batch_extract_cdxml

        target = Path(args.cdxml)
        out_csv = Path(args.out) if args.out else (target.parent if target.is_file() else target) / "cdxml_smiles.csv"
        try:
            rows = batch_extract_cdxml(target, out_csv)
        except (RuntimeError, ImportError, OSError) as exc:
            print(f"CDXML extraction failed: {exc}", file=sys.stderr)
            return 1
        print(f"Extracted {len(rows)} molecules -> {out_csv}")
        return 0

    if args.status:
        studio = find_studio_binary()
        server = find_server_binary()
        health = server_health(f"http://127.0.0.1:{args.port}")
        print(json.dumps({
            "version": __version__,
            "studio_bin": studio,
            "server_bin": server,
            "cache_dir": str(get_cache_dir()),
            "server_health": health,
            "releases": f"https://github.com/{GITHUB_REPO}/releases/tag/{RELEASE_TAG}",
        }, indent=2, ensure_ascii=False))
        return 0

    if args.download:
        try:
            saved = ensure_server_binary(quiet=False)
            print(f"Ready: {saved}")
            return 0
        except (urllib.error.URLError, RuntimeError, OSError) as exc:
            print(f"Download failed: {exc}", file=sys.stderr)
            return 1

    if args.mcp:
        try:
            srv = find_server_binary() if args.no_download else ensure_server_binary(quiet=True)
        except (urllib.error.URLError, RuntimeError, OSError) as exc:
            print(f"molforge-server auto-download failed: {exc}", file=sys.stderr)
            return 1
        if not srv:
            print(
                f"molforge-server binary not found. Set MOLFORGE_SERVER_BIN or run `molforge --download`.",
                file=sys.stderr,
            )
            return 1
        return subprocess.call([srv, "--mcp", *extra])

    if args.server:
        try:
            srv = find_server_binary() if args.no_download else ensure_server_binary(quiet=False)
        except (urllib.error.URLError, RuntimeError, OSError) as exc:
            print(f"molforge-server auto-download failed: {exc}", file=sys.stderr)
            return 1
        if not srv:
            print(
                f"molforge-server binary not found. Set MOLFORGE_SERVER_BIN or download from:\n"
                f"  https://github.com/{GITHUB_REPO}/releases/tag/{RELEASE_TAG}",
                file=sys.stderr,
            )
            return 1
        env = dict(os.environ)
        env.setdefault("MOLFORGE_PORT", str(args.port))
        return subprocess.call([srv, *extra], env=env)

    studio = find_studio_binary()
    if studio:
        return subprocess.call([studio, *extra])

    print(
        f"MolForge Studio desktop binary was not found locally.\n"
        f"Download v{__version__} installer or portable app from:\n"
        f"  https://github.com/{GITHUB_REPO}/releases/tag/{RELEASE_TAG}\n"
        f"Or run `molforge --server` / `molforge --mcp` to auto-fetch the Rust core.",
        file=sys.stderr,
    )
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
