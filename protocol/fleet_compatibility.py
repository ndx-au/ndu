#!/usr/bin/env python3
"""Validate the pinned NDU fixture matrix and select each fleet role independently."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

from decode import CAPABILITY_VOCAB

ROOT = Path(__file__).resolve().parent.parent
MATRIX = ROOT / "protocol/fixtures/p04-compatibility.json"
ROLE_TO_TOOL = {
    "ops-mon-producer": "ops-mon",
    "ops-mon-viewer": "ops-mon",
    "resource-cop-provider": "resource-cop",
    "sleepi-provider": "sleepi",
    "ops-man-viewer": "ops-man",
}


def read_fixture(pin: dict[str, str]) -> bytes:
    relative = Path(pin["path"])
    path = (ROOT / relative).resolve()
    if relative.is_absolute() or ".." in relative.parts or not path.is_relative_to(ROOT):
        raise ValueError(f"fixture path is outside the checkout: {relative}")
    if not re.fullmatch(r"[0-9a-f]{40}", pin["revision"]):
        raise ValueError(f"invalid fixture source revision: {relative}")
    try:
        data = path.read_bytes()
    except OSError as exc:
        raise ValueError(f"fixture is unavailable: {relative}") from exc
    if hashlib.sha256(data).hexdigest() != pin["sha256"]:
        raise ValueError(f"fixture digest mismatch: {relative}")
    return data


def version_tuple(version: str) -> tuple[int, ...]:
    if not isinstance(version, str) or not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version):
        raise ValueError(f"invalid fixture version: {version!r}")
    return tuple(int(part) for part in version.split("."))


def load_matrix(path: Path = MATRIX) -> dict:
    matrix = json.loads(path.read_bytes())
    if type(matrix["schema"]) is not int or matrix["schema"] != 1:
        raise ValueError("unknown fleet matrix schema")
    mesh = matrix["meshd"]
    if type(mesh["protocol_major"]) is not int or mesh["protocol_major"] != 1:
        raise ValueError("unsupported Mesh protocol major in matrix")
    if mesh["release"] is not None or mesh["native_qualification"] != "missing":
        raise ValueError("this fixture matrix has no native meshd release")
    installer = matrix["installer"]
    manifest = json.loads(read_fixture(installer["manifest"]))
    if manifest["schema"] != 3 or not manifest["synthetic"] or installer["evidence"] != "fixture":
        raise ValueError("expected the pinned P01 synthetic manifest")
    if any(installer[key] != manifest["installer"][key] for key in ("version", "publisher")):
        raise ValueError("installer does not match the pinned P01 manifest")

    roles = matrix["roles"]
    if set(roles) != set(ROLE_TO_TOOL):
        raise ValueError("matrix must declare all five fleet roles")
    for role, tool in ROLE_TO_TOOL.items():
        spec = roles[role]
        if spec["tool"] != tool or spec["evidence"] != "fixture" or spec["native_qualification"] != "unknown":
            raise ValueError(f"invalid fixture role: {role}")
        if (spec["capability"] not in CAPABILITY_VOCAB
                or CAPABILITY_VOCAB[spec["capability"]] != "supported"
                or not spec["capability"].startswith(tool + ".")):
            raise ValueError(f"unsupported declared capability: {role}")
        if spec["fixture_version"] != manifest["tools"][tool]["version"]:
            raise ValueError(f"fixture version does not match the P01 manifest: {role}")
        if not version_in_range(spec["fixture_version"], spec["versions"]):
            raise ValueError(f"pinned fixture revision is outside the version range: {role}")
        read_fixture(spec["fixture"])

    releases = matrix["published_alpha"]
    if set(releases) != set(ROLE_TO_TOOL.values()):
        raise ValueError("matrix must declare all four historical publishers")
    for tool, release in releases.items():
        if (release["publisher"] != f"ndx-au/{tool}" or release["tag"] != "v0.1.0-alpha.3"
                or release["native_qualification"] != "unknown" or not release["assets"]
                or any(not re.fullmatch(r"sha256:[0-9a-f]{64}", digest) for digest in release["assets"].values())):
            raise ValueError(f"invalid historical release pin: {tool}")
    return matrix


def version_in_range(version: str, allowed: dict[str, str]) -> bool:
    return version_tuple(allowed["min"]) <= version_tuple(version) < version_tuple(allowed["before"])


def fixture_candidates(matrix: dict) -> dict:
    return {
        role: {"version": spec["fixture_version"], "capabilities": [spec["capability"]]}
        for role, spec in matrix["roles"].items()
    }


def resolve(matrix: dict, participants: dict, mesh_major: int) -> dict:
    if not isinstance(participants, dict) or set(participants) - set(matrix["roles"]):
        raise ValueError("participants must be keyed by known fleet role")
    results = {}
    for role, spec in matrix["roles"].items():
        participant = participants.get(role)
        version = participant.get("version") if isinstance(participant, dict) else None
        capability = spec["capability"]
        if participant is None:
            reason = "missing"
        elif type(mesh_major) is not int or mesh_major != matrix["meshd"]["protocol_major"]:
            reason = "unknown-major"
        elif version is None:
            reason = "unknown-version"
        else:
            caps = participant.get("capabilities", [])
            if not isinstance(caps, list) or capability not in caps:
                reason = "unsupported-capability"
            else:
                try:
                    in_range = version_in_range(version, spec["versions"])
                except ValueError:
                    reason = "unknown-version"
                else:
                    reason = "supported" if in_range else "out-of-range"
        results[role] = {
            "capability": capability,
            "version": version,
            "mesh_allowed": reason == "supported",
            "status": reason,
            "evidence": spec["evidence"],
        }
    return results


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--matrix", type=Path, default=MATRIX)
    parser.add_argument("--participants", type=Path, help="resolve this JSON role-to-participant map")
    parser.add_argument("--mesh-major", type=int)
    args = parser.parse_args()
    try:
        matrix = load_matrix(args.matrix)
        candidates = fixture_candidates(matrix) if args.participants is None else json.loads(args.participants.read_bytes())
        mesh_major = matrix["meshd"]["protocol_major"] if args.mesh_major is None else args.mesh_major
        decisions = resolve(matrix, candidates, mesh_major)
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as exc:
        print(f"invalid fleet matrix or participants: {exc}", file=sys.stderr)
        return 2
    print(json.dumps({"installer_version": matrix["installer"]["version"], "mesh_major": mesh_major,
                      "roles": decisions}, sort_keys=True))
    return 0 if all(decision["mesh_allowed"] for decision in decisions.values()) else 2


if __name__ == "__main__":
    raise SystemExit(main())
