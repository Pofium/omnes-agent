#!/usr/bin/env python3
"""Generate latest.json and SHA256SUMS.txt from built OmnesAgent release artifacts."""

from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import sys
from pathlib import Path

ASSET_PATTERNS: list[tuple[str, tuple[str, ...]]] = [
    ("windows-x64-installer", ("OmnesAgent-Setup-", "-x64.exe")),
    ("windows-x64-portable", ("OmnesAgent-portable-", "-win-x64.zip")),
    ("macos-arm64-dmg", ("OmnesAgent-", "-macos-arm64.dmg")),
    ("macos-arm64-zip", ("OmnesAgent-", "-macos-arm64.zip")),
    ("macos-x64-dmg", ("OmnesAgent-", "-macos-x64.dmg")),
    ("macos-x64-zip", ("OmnesAgent-", "-macos-x64.zip")),
    ("linux-x64-deb", ("omnesagent-desktop_", "_amd64.deb")),
    ("linux-x64-flatpak", ("OmnesAgent-", "-x86_64.flatpak")),
    ("server-linux-amd64", ("omnesagent-server-", "-linux-amd64.tar.gz")),
    ("server-linux-arm64", ("omnesagent-server-", "-linux-arm64.tar.gz")),
]


def compute_sha256(file_path: Path) -> str:
    """Compute lowercase hexadecimal SHA-256 digest for a file."""
    hasher = hashlib.sha256()
    with file_path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def classify_asset(filename: str) -> str | None:
    """Map an artifact filename to its canonical latest.json platform key."""
    for key, (prefix, suffix) in ASSET_PATTERNS:
        if filename.startswith(prefix) and filename.endswith(suffix):
            return key
    return None


def build_manifest(
    artifacts_dir: Path,
    version: str,
    repo: str,
    notes: str,
) -> tuple[dict[str, object], list[str]]:
    """Scan artifacts_dir and construct the latest.json object and SHA256SUMS lines."""
    if not artifacts_dir.is_dir():
        raise FileNotFoundError(f"Artifacts directory does not exist: {artifacts_dir}")

    clean_version = version.lstrip("v")
    tag = f"v{clean_version}"
    base_dl = f"https://github.com/{repo}/releases/download/{tag}"

    assets: dict[str, dict[str, object]] = {}
    checksum_lines: list[str] = []

    for entry in sorted(artifacts_dir.iterdir(), key=lambda p: p.name):
        if not entry.is_file():
            continue
        if entry.name in {"latest.json", "SHA256SUMS.txt"}:
            continue
        digest = compute_sha256(entry)
        checksum_lines.append(f"{digest}  {entry.name}")
        asset_key = classify_asset(entry.name)
        if asset_key is not None:
            assets[asset_key] = {
                "name": entry.name,
                "url": f"{base_dl}/{entry.name}",
                "sha256": digest,
                "size_bytes": entry.stat().st_size,
            }

    manifest: dict[str, object] = {
        "version": clean_version,
        "tag": tag,
        "repo": repo,
        "published_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "notes_url": f"https://github.com/{repo}/releases/tag/{tag}",
        "notes": notes,
        "assets": assets,
    }
    return manifest, checksum_lines


def main(argv: list[str] | None = None) -> int:
    """CLI entrypoint for generating latest.json and SHA256SUMS.txt."""
    parser = argparse.ArgumentParser(description="Generate OmnesAgent release manifest.")
    parser.add_argument("--artifacts-dir", required=True, type=Path)
    parser.add_argument("--version", required=True, type=str)
    parser.add_argument("--repo", default="Pofium/omnes-agent", type=str)
    parser.add_argument("--notes-file", default=None, type=Path)
    args = parser.parse_args(argv)

    notes = ""
    if args.notes_file is not None and args.notes_file.is_file():
        notes = args.notes_file.read_text(encoding="utf-8")

    manifest, checksum_lines = build_manifest(
        artifacts_dir=args.artifacts_dir,
        version=args.version,
        repo=args.repo,
        notes=notes,
    )
    (args.artifacts_dir / "latest.json").write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    (args.artifacts_dir / "SHA256SUMS.txt").write_text(
        "\n".join(checksum_lines) + ("\n" if checksum_lines else ""),
        encoding="ascii",
    )
    print(f"Generated latest.json ({len(manifest['assets'])} mapped assets) and SHA256SUMS.txt")
    return 0


if __name__ == "__main__":
    sys.exit(main())
