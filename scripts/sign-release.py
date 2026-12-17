#!/usr/bin/env python3
"""Sign or verify a complete, assembled public NDU release directory."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path


from release_layout import BUNDLES, HOSTS, MARKER, release_assets

MANIFEST = "ndu-release-v1.json"
PUBLIC_KEY = "195c232463917e04ac2e517ab8f8a83b932d05e5a2dfa9148187530a3dbf5a8d"
KEY_ID = "ndu-release-2026-12"
ED25519_SPKI_PREFIX = bytes.fromhex("302a300506032b6570032100")


def sha256(path):
    if path.is_symlink() or not path.is_file() or path.stat().st_size == 0:
        raise ValueError(f"Missing or invalid release asset: {path.name}")
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def sums(digests):
    return "".join(f"{digest}  {name}\n" for name, digest in sorted(digests.items()))


def checked_digests(directory, extra, hosts=HOSTS):
    digests = {name: sha256(directory / name) for name in sorted(release_assets(hosts))}
    sha256(directory / MARKER)
    marker = json.loads((directory / MARKER).read_bytes())
    if marker != {"schema": 1, "assets": digests}:
        raise ValueError(f"Release asset digests do not match {MARKER}")
    expected = release_assets(hosts) | extra | {MARKER, "SHA256SUMS"}
    if {path.name for path in directory.iterdir()} != expected:
        raise ValueError("Unexpected files in release directory")
    digests[MARKER] = sha256(directory / MARKER)
    digests.update({name: sha256(directory / name) for name in extra})
    sha256(directory / "SHA256SUMS")
    if (directory / "SHA256SUMS").read_text() != sums(digests):
        raise ValueError("Release asset digests do not match SHA256SUMS")
    return digests


def tag_channel(tag):
    number = r"(?:0|[1-9][0-9]*)"
    match = re.fullmatch(rf"v{number}\.{number}\.{number}(?:-(alpha|beta)\.{number})?", tag)
    if match is None:
        raise ValueError("Expected a versioned alpha, beta or stable tag")
    return match.group(1) or "stable"


def manifest(tag, digests, hosts=HOSTS):
    version = tag[1:]
    hosts = sorted(hosts)

    def artifacts(binary):
        return {
            host: {
                "asset": f"{binary}-{host}",
                "sha256": "sha256:" + digests[f"{binary}-{host}"],
                "url": None,
            }
            for host in hosts
        }

    # The order and explicit nulls match canonical_signing_bytes in src/manifest.rs.
    return {
        "schema": 3,
        "synthetic": False,
        "channel": tag_channel(tag),
        "tag": tag,
        "host": None,
        "installer": {
            "version": version,
            "publisher": "ndx-au/ndu",
            "compatible_range": None,
            "digest": None,
            "targets": artifacts("ndx-dev-utils"),
            "ndu_command": True,
        },
        "tools": {
            tool: {
                "version": version,
                "publisher": f"ndx-au/{tool}",
                "compatible_range": None,
                "asset": None,
                "sha256": None,
                "url": None,
                "hashes": None,
                "targets": {
                    host: {
                        binary: "sha256:" + digests[f"{binary}-{host}"]
                        for binary in sorted(BUNDLES[tool])
                    }
                    for host in hosts
                },
            }
            for tool in sorted(BUNDLES)
            if tool != "ndu"
        },
        "wsl2": None,
        "signature": None,
        "meshd": {"version": version, "targets": artifacts("meshd")},
    }


def minimum_glibc(directory, host):
    versions = []
    for bins in BUNDLES.values():
        for binary in bins:
            asset = directory / f"{binary}-{host}"
            with asset.open("rb") as stream:
                if stream.read(4) != b"\x7fELF":
                    continue
            elf_versions = subprocess.check_output(
                ["readelf", "--wide", "--version-info", asset],
                env={**os.environ, "LC_ALL": "C"}, text=True, stderr=subprocess.PIPE,
            )
            versions.extend(
                tuple(map(int, version.split(".")))
                for version in re.findall(r"\bName: GLIBC_([0-9]+(?:\.[0-9]+)+)\s", elf_versions)
            )
    return ".".join(map(str, max(versions))) if versions else None


def catalogue(directory, tag, digests, hosts=HOSTS):
    result = {
        "schema": 1,
        "tag": tag,
        **{
            f"installer_sha256_{host}": digests[f"ndx-dev-utils-{host}"]
            for host in sorted(hosts)
        },
    }
    for host in sorted(hosts):
        if host.startswith("linux-") and (version := minimum_glibc(directory, host)):
            result[f"minimum_glibc_{host}"] = version
    return result


def canonical_json(document):
    return json.dumps(document, separators=(",", ":")).encode()


def write_json(path, document):
    path.write_text(json.dumps(document, indent=2) + "\n")


def openssl(*args):
    return subprocess.run(
        ["openssl", *args], capture_output=True, check=True
    ).stdout


def sign(directory, output, tag, signing_key, pin, hosts=HOSTS):
    channel = tag_channel(tag)
    digests = checked_digests(directory, set(), hosts)
    expected_key = ED25519_SPKI_PREFIX + bytes.fromhex(pin)
    if openssl("pkey", "-in", signing_key, "-pubout", "-outform", "DER") != expected_key:
        raise ValueError("Signing key does not match the pinned NDU release key")
    document = manifest(tag, digests, hosts)
    with tempfile.TemporaryDirectory() as scratch:
        payload = Path(scratch) / "payload"
        payload.write_bytes(canonical_json(document))
        signature = openssl("pkeyutl", "-sign", "-rawin", "-inkey", signing_key, "-in", payload)
    document["signature"] = {
        "algorithm": "ed25519",
        "key_id": KEY_ID,
        "public_key": pin,
        "sig": signature.hex(),
    }
    output.mkdir()
    try:
        for name in digests:
            shutil.copy2(directory / name, output / name)
        write_json(output / MANIFEST, document)
        channel_file = f"{channel}.json"
        write_json(output / channel_file, catalogue(output, tag, digests, hosts))
        digests.update({name: sha256(output / name) for name in (MANIFEST, channel_file)})
        (output / "SHA256SUMS").write_text(sums(digests))
        verify(output, tag, pin, hosts)
    except BaseException:
        shutil.rmtree(output)
        raise


def verify(directory, tag, pin, hosts=HOSTS):
    channel_file = f"{tag_channel(tag)}.json"
    digests = checked_digests(directory, {MANIFEST, channel_file}, hosts)
    if json.loads((directory / channel_file).read_bytes()) != catalogue(directory, tag, digests, hosts):
        raise ValueError("Public catalogue does not match the signed release assets")
    document = json.loads((directory / MANIFEST).read_bytes())
    signature = document.get("signature")
    if (not isinstance(signature, dict) or signature.get("public_key") != pin
            or signature.get("key_id") != KEY_ID or signature.get("algorithm") != "ed25519"):
        raise ValueError("Missing or untrusted release signature")
    sig_hex = signature.get("sig")
    if not isinstance(sig_hex, str) or not re.fullmatch(r"[0-9a-f]{128}", sig_hex):
        raise ValueError("Invalid Ed25519 release signature")
    document["signature"] = None
    expected = manifest(tag, digests, hosts)
    if document != expected:
        raise ValueError("Signed manifest does not match the release assets")
    with tempfile.TemporaryDirectory() as scratch:
        payload = Path(scratch) / "payload"
        payload.write_bytes(canonical_json(expected))
        key = Path(scratch) / "pubkey"
        key.write_bytes(ED25519_SPKI_PREFIX + bytes.fromhex(pin))
        sig = Path(scratch) / "signature"
        sig.write_bytes(bytes.fromhex(sig_hex))
        openssl("pkeyutl", "-verify", "-rawin", "-pubin", "-keyform", "DER",
                "-inkey", key, "-in", payload, "-sigfile", sig)


def verify_public(tag, pin, hosts=HOSTS):
    channel = tag_channel(tag)
    base = f"https://github.com/ndx-au/ndu/releases/download/{tag}"
    names = release_assets(hosts) | {MARKER, "SHA256SUMS", MANIFEST, f"{channel}.json"}
    with tempfile.TemporaryDirectory() as scratch:
        directory = Path(scratch)
        for name in sorted(names):
            subprocess.run(
                [
                    "curl", "-q", "--proto", "=https", "--proto-redir", "=https",
                    "--connect-timeout", "10", "--max-time", "180",
                    "--retry", "2", "--retry-connrefused", "--retry-max-time", "60",
                    "--fail", "--silent", "--show-error", "--location",
                    "--output", directory / name, "--", f"{base}/{name}",
                ],
                capture_output=True, check=True,
            )
        verify(directory, tag, pin, hosts)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    for name in ("sign", "verify", "verify-public"):
        command = actions.add_parser(name)
        if name != "verify-public":
            command.add_argument("directory", type=Path)
        command.add_argument("--tag", required=True)
        command.add_argument("--target", action="append", choices=HOSTS,
                             help="Expected alpha target (repeat for each, default all)")
        command.add_argument("--public-key", default=PUBLIC_KEY, help="Override only for fixtures")
        if name == "sign":
            command.add_argument("output", type=Path)
            command.add_argument("--signing-key", type=Path, required=True)
    args = parser.parse_args()
    try:
        if not re.fullmatch(r"[0-9a-f]{64}", args.public_key):
            raise ValueError("Expected a 32-byte lowercase hexadecimal public key")
        hosts = args.target or HOSTS
        if set(hosts) != set(HOSTS) and tag_channel(args.tag) != "alpha":
            raise ValueError("Only alpha releases may specify a subset of targets")
        if args.action == "sign":
            sign(args.directory, args.output, args.tag, args.signing_key, args.public_key, hosts)
        elif args.action == "verify":
            verify(args.directory, args.tag, args.public_key, hosts)
        else:
            verify_public(args.tag, args.public_key, hosts)
    except subprocess.CalledProcessError as error:
        detail = error.stderr
        if isinstance(detail, bytes):
            detail = detail.decode(errors="replace")
        parser.exit(1, f"{error.cmd[0]} failed: {(detail or '').strip()}\n")
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
