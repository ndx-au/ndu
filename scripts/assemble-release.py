#!/usr/bin/env python3
"""Assemble one NDU prerelease from all four native CI artifact sets."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil

HOSTS = ("linux-x86_64", "linux-aarch64", "darwin-x86_64", "darwin-aarch64")
BUNDLES = {
    "ndu": ("ndx-dev-utils", "meshd"),
    "resource-cop": ("rcop", "resource-copd", "resource-cop-tray", "resource-cop-ui"),
    "ops-man": ("ops-man",),
    "ops-mon": ("ops-mon",),
    "sleepi": ("sleepi",),
}


def assemble(artifacts, output):
    root = Path(__file__).resolve().parent.parent
    sources = {
        f"{binary}-{host}": artifacts / f"{bundle}-{host}" / f"{binary}-{host}"
        for host in HOSTS
        for bundle, binaries in BUNDLES.items()
        for binary in binaries
    }
    sources.update({
        "install.sh": root / "install.sh",
        "ndx-dev-utils": root / "scripts/ndx-dev-utils",
        "LICENSE": root / "LICENSE",
        "LICENSE-Crossterm": root / "vendor/crossterm/LICENSE",
        "THIRD-PARTY-NOTICES.md": root / "docs/release-notices.md",
        "SOURCE-ATTRIBUTION.md": root / "docs/native-workspace-import.md",
    })
    for name, source in sources.items():
        if not source.is_file() or source.is_symlink() or source.stat().st_size == 0:
            raise ValueError(f"Missing or invalid staged asset {name}: {source}")
    output.mkdir()
    digests = {}
    for name, source in sorted(sources.items()):
        destination = output / name
        shutil.copyfile(source, destination)
        destination.chmod(0o644 if name.startswith(("LICENSE", "THIRD-PARTY-", "SOURCE-")) else 0o755)
        with destination.open("rb") as stream:
            digests[name] = hashlib.file_digest(stream, "sha256").hexdigest()
    marker_name = "ndu-consolidated-v1.json"
    marker = output / marker_name
    marker.write_text(json.dumps({"schema": 1, "assets": digests}, indent=2) + "\n")
    digests[marker_name] = hashlib.sha256(marker.read_bytes()).hexdigest()
    (output / "SHA256SUMS").write_text(
        "".join(f"{digest}  {name}\n" for name, digest in sorted(digests.items()))
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifacts", type=Path, help="Directory containing native CI artifact directories")
    parser.add_argument("output", type=Path, help="New directory for the complete prerelease")
    args = parser.parse_args()
    try:
        assemble(args.artifacts, args.output)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
