#!/usr/bin/env python3
"""Install a private offline Linux candidate into two empty test homes."""

import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys

from release_layout import BUNDLES, HOSTS


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def main(root, binaries):
    host = "linux-x86_64"
    dist = root / "dist"
    dist.mkdir(mode=0o700)
    signing = runpy.run_path(str(Path(__file__).with_name("sign-release.py")))
    assets = {}
    for bundle, names in BUNDLES.items():
        for name in names:
            if name in {"resource-cop-tray", "resource-cop-ui"}:
                continue
            path = dist / (f"{name}-{host}" if bundle == "ndu" else name)
            shutil.copy2(binaries / name, path)
            assets[name] = path

    hashes = {
        f"{name}-{target}": digest(assets[name]) if target == host and name in assets else "0" * 64
        for names in BUNDLES.values() for name in names for target in HOSTS
    }
    manifest = signing["manifest"]("v0.1.0-alpha.999", hashes)
    for item in [manifest["installer"], manifest["meshd"], *manifest["tools"].values()]:
        item["targets"] = {host: item["targets"][host]}
    rcop_targets = manifest["tools"]["resource-cop"]["targets"]
    rcop_targets[host] = {
        name: f"sha256:{digest(assets[name])}" for name in ("rcop", "resource-copd")
    }

    key = dist / "key.pem"
    payload = dist / "payload"
    signed = dist / "manifest.json"

    def openssl(*args):
        return subprocess.check_output(["openssl", *args])

    openssl("genpkey", "-algorithm", "ed25519", "-out", key)
    try:
        pin = openssl("pkey", "-in", key, "-pubout", "-outform", "DER")[-32:].hex()
        payload.write_bytes(signing["canonical_json"](manifest))
        signature = openssl("pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", payload).hex()
    finally:
        key.unlink()
    manifest["signature"] = {
        "algorithm": "ed25519", "key_id": "offline-test", "public_key": pin, "sig": signature
    }
    signed.write_text(json.dumps(manifest))

    for node in ("a", "b"):
        home = root / f"h{node}"
        runtime = root / f"r{node}"
        for directory in (home, runtime):
            directory.mkdir(mode=0o700)
        env = dict(HOME=str(home), XDG_RUNTIME_DIR=str(runtime), PATH="/usr/bin:/bin",
                   TMPDIR=str(root), TMP=str(root), TEMP=str(root))
        with (dist / f"install-{node}.log").open("wb") as log:
            subprocess.run(
                [assets["ndx-dev-utils"], "--manifest", signed, "--pinned-key", pin,
                 "--binaries-only", "--plain"],
                cwd=dist, env=env, check=True, stdout=log, stderr=log, timeout=45,
            )
        for name, asset in assets.items():
            assert digest(home / ".local/bin" / name) == digest(asset), name
    print("Offline installer verified the manifest and both installed homes matched asset digests.")


if __name__ == "__main__":
    main(*(Path(arg).resolve(strict=True) for arg in sys.argv[1:]))
