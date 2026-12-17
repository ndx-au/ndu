#!/usr/bin/env python3
"""Assemble one NDU prerelease from the specified native artifact sets."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil

from release_layout import BUNDLES, HOSTS, MARKER, SUPPORT_FILES, release_assets


def assemble(artifacts, output, hosts=HOSTS):
    release_assets(hosts)
    root = Path(__file__).resolve().parent.parent
    sources = {
        f"{binary}-{host}": artifacts / f"{bundle}-{host}" / f"{binary}-{host}"
        for host in hosts
        for bundle, binaries in BUNDLES.items()
        for binary in binaries
    }
    sources.update({name: root / relative for name, relative in SUPPORT_FILES.items()})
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
    marker = output / MARKER
    marker.write_text(json.dumps({"schema": 1, "assets": digests}, indent=2) + "\n")
    digests[MARKER] = hashlib.sha256(marker.read_bytes()).hexdigest()
    (output / "SHA256SUMS").write_text(
        "".join(f"{digest}  {name}\n" for name, digest in sorted(digests.items()))
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifacts", type=Path, help="Directory containing native CI artifact directories")
    parser.add_argument("output", type=Path, help="New directory for the complete prerelease")
    parser.add_argument("--target", action="append", choices=HOSTS,
                        help="Include this target (repeat for each, default all)")
    args = parser.parse_args()
    try:
        assemble(args.artifacts, args.output, args.target or HOSTS)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
