#!/usr/bin/env python3
"""Assemble and verify the seven-platform release manifest from built packages."""

import argparse
import hashlib
import json
import re
import shutil
from pathlib import Path


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--assets", type=Path, required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--previous-version")
    parser.add_argument("--repo", default="ShinRyu04/Nakroth")
    parser.add_argument("--installers", type=Path, default=Path("scripts"))
    parser.add_argument("--check-only", action="store_true")
    args = parser.parse_args()

    version_pattern = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+")
    if not version_pattern.fullmatch(args.version):
        parser.error("version must use MAJOR.MINOR.PATCH")
    major, minor, patch = map(int, args.version.split("."))
    previous = args.previous_version
    if previous is None:
        if patch == 0:
            parser.error("pass --previous-version for a new minor or major version")
        previous = f"{major}.{minor}.{patch - 1}"
    if not version_pattern.fullmatch(previous):
        parser.error("previous version must use MAJOR.MINOR.PATCH")
    if tuple(map(int, previous.split("."))) >= (major, minor, patch):
        parser.error("previous version must precede the release version")
    if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", args.repo):
        parser.error("invalid GitHub repository")

    names = {
        "windows_exe": f"Nakroth-Setup-{args.version}-x64.exe",
        "windows_zip": "Nakroth-Windows-x64-Portable.zip",
        "linux_deb": f"nakroth_{args.version}_amd64.deb",
        "linux_rpm": f"nakroth-{args.version}-1.x86_64.rpm",
        "linux_appimage": f"Nakroth-{args.version}-x86_64.AppImage",
        "macos_dmg": f"Nakroth-{args.version}-arm64.dmg",
        "macos_pkg": f"Nakroth-{args.version}-arm64.pkg",
    }
    assets = args.assets
    missing = [name for name in names.values() if not (assets / name).is_file()]
    if missing:
        parser.error("missing release packages: " + ", ".join(missing))

    tag = f"v{args.version}"
    base = f"https://github.com/{args.repo}/releases/download/{tag}"
    platforms = {}
    checksums = []
    for key, name in names.items():
        package = assets / name
        with package.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        checksums.append(f"{digest}  {name}")
        platforms[key] = {
            "filename": name,
            "url": f"{base}/{name}",
            "sha256": digest,
            "size_mb": round(package.stat().st_size / (1024 * 1024), 2),
        }

    expected = set(names.values()) | {"install.ps1", "install.sh", "latest.json", "SHA256SUMS.txt"}
    if args.check_only:
        actual_files = {path.name for path in assets.iterdir() if path.is_file()}
        assert actual_files == expected, "release directory does not contain exactly 11 expected files"
        existing = json.loads((assets / "latest.json").read_text(encoding="utf-8"))
        assert existing["version"] == args.version
        assert existing["tag"] == tag
        assert existing["release_url"] == f"https://github.com/{args.repo}/releases/tag/{tag}"
        assert existing["checksums_url"] == f"{base}/SHA256SUMS.txt"
        assert existing["platforms"] == platforms, "manifest package metadata differs from actual files"
        if (major, minor, patch) >= (1, 1, 10):
            assert existing["previous_release"] == {
                "version": previous,
                "release_url": f"https://github.com/{args.repo}/releases/tag/v{previous}",
                "manifest_url": f"https://github.com/{args.repo}/releases/download/v{previous}/latest.json",
            }, "previous release link differs from expected version"
        actual = (assets / "SHA256SUMS.txt").read_text(encoding="ascii").splitlines()
        assert set(actual) == set(checksums), "checksum list differs from actual packages"
        print(f"Validated {len(platforms)} packages against {assets}")
        return

    for filename in ("install.ps1", "install.sh"):
        shutil.copyfile(args.installers / filename, assets / filename)
    (assets / "SHA256SUMS.txt").write_text("\n".join(checksums) + "\n", encoding="ascii")
    manifest = {
        "version": args.version,
        "tag": tag,
        "release_url": f"https://github.com/{args.repo}/releases/tag/{tag}",
        "checksums_url": f"{base}/SHA256SUMS.txt",
        "platforms": platforms,
        "previous_release": {
            "version": previous,
            "release_url": f"https://github.com/{args.repo}/releases/tag/v{previous}",
            "manifest_url": f"https://github.com/{args.repo}/releases/download/v{previous}/latest.json",
        },
    }
    (assets / "latest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    expected = set(names.values()) | {"install.ps1", "install.sh", "latest.json", "SHA256SUMS.txt"}
    actual = {path.name for path in assets.iterdir() if path.is_file()}
    if actual != expected:
        parser.error(f"release directory must contain exactly 11 files; extra: {sorted(actual - expected)}")
    print(f"Staged {len(expected)} verified files for {tag} in {assets}")


if __name__ == "__main__":
    main()
