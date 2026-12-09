#!/usr/bin/env python3
"""Writes clipboardx-manifest.json for the in-app updater (unsigned fork manifest).

usage: make_update_manifest.py <tag> <owner/repo> <artifacts_dir> <published_at> <notes_file>

The app trusts an unsigned manifest only for assets served from this repository's
GitHub Releases over HTTPS, and checks each download against the SHA-256 recorded here.
"""
import hashlib
import json
import os
import sys

PLATFORM_ASSETS = [
    ("windows-x86_64", "clipboardx-windows-x86_64-portable.zip"),
    ("macos-aarch64", "clipboardx-macos-aarch64.zip"),
]


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 16), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    if len(sys.argv) < 6:
        sys.exit(__doc__)
    tag, repo, artifacts, published_at, notes_file = sys.argv[1:6]
    version = tag.lstrip("vV")
    lower = version.lower()
    channel = "beta" if any(k in lower for k in ("-beta", "-rc", "-alpha")) else "stable"
    notes = ""
    if os.path.isfile(notes_file):
        with open(notes_file, encoding="utf-8") as f:
            notes = f.read().strip()
    if not notes:
        notes = f"ClipboardX {tag}"
    assets = {}
    for platform, name in PLATFORM_ASSETS:
        path = os.path.join(artifacts, name)
        if not os.path.isfile(path):
            continue
        assets[platform] = {
            "url": f"https://github.com/{repo}/releases/download/{tag}/{name}",
            "sha256_hex": sha256_file(path),
            "signature_hex": "",
            "size_bytes": os.path.getsize(path),
        }
    if not assets:
        sys.exit(f"no update assets found under {artifacts}")
    manifest = {
        "schema_version": 1,
        "version": version,
        "channel": channel,
        "published_at": published_at,
        "notes": notes,
        "assets": assets,
    }
    out = os.path.join(artifacts, "clipboardx-manifest.json")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(manifest, f, ensure_ascii=False, indent=2)
    print(f"update manifest written to {out}: {sorted(assets)}")


if __name__ == "__main__":
    main()
