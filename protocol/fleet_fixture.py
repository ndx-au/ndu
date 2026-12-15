#!/usr/bin/env python3
"""Run the offline NDU fleet producer and its independent fixture readers."""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

import adapters
import decode
from fleet_compatibility import fixture_candidates, load_matrix, read_fixture, resolve

PROVIDERS = {
    "ops-mon": "ops-mon-producer",
    "resource-cop": "resource-cop-provider",
    "sleepi": "sleepi-provider",
}
VIEWERS = {"ops-mon": "ops-mon-viewer", "ops-man": "ops-man-viewer"}


def encode(data: dict) -> bytes:
    return json.dumps(data, sort_keys=True, separators=(",", ":"), allow_nan=False).encode("utf-8")


def summarize(frame: dict) -> dict:
    result, _ = decode.decode_summary_frame(encode(frame))
    return result


def produce(args: argparse.Namespace) -> dict:
    matrix = load_matrix()
    candidates = fixture_candidates(matrix)
    if args.participants is not None:
        candidates = json.loads(args.participants.read_bytes())
    roles = resolve(matrix, candidates, args.mesh_major)
    paths = {}
    for source in args.source:
        tool, separator, path = source.partition("=")
        if not separator or not path or tool not in PROVIDERS or tool in paths or tool in args.without:
            raise ValueError(f"invalid source override for {tool}")
        paths[tool] = Path(path)

    spec = matrix["roles"]
    frame = json.loads(read_fixture(spec["ops-man-viewer"]["fixture"]))
    local_providers, mesh_providers, sources = {}, {}, {}
    for tool, role in PROVIDERS.items():
        if tool in args.without:
            sources[tool] = {"state": "missing"}
            continue
        try:
            if tool in paths:
                with paths[tool].open("rb") as file:
                    raw = file.read(decode.MAX_FRAME_BYTES + 2)
            else:
                raw = read_fixture(spec[role]["fixture"])
            provider = adapters.adapt_bytes(tool, raw)["provider"]
            if provider is None:
                sources[tool] = {"state": "missing"}
                continue
            # Apply the wire validator to each provider before admitting it.
            report = summarize(dict(frame, providers={tool: provider}))
        except FileNotFoundError:
            sources[tool] = {"state": "missing"}
            continue
        except OSError:
            sources[tool] = {"state": "missing", "reason": "unreadable"}
            continue
        except decode.DecodeError as exc:
            sources[tool] = {"state": "malformed", "reason": exc.reason}
            continue
        local_providers[tool] = provider
        if roles[role]["mesh_allowed"]:
            mesh_providers[tool] = provider
            sources[tool] = {"state": report["freshness"][tool]}
        else:
            sources[tool] = {"state": "incompatible", "reason": roles[role]["status"]}

    local = dict(frame, providers=local_providers)
    mesh = dict(frame, providers=mesh_providers) if not args.no_mesh else None
    return {"evidence": "fixture", "local": local, "mesh": mesh, "sources": sources,
            "viewer_mesh_allowed": {viewer: roles[role]["mesh_allowed"] for viewer, role in VIEWERS.items()}}


def view(tool: str, payload: dict) -> dict:
    can_use_mesh = payload["mesh"] is not None and payload["viewer_mesh_allowed"].get(tool) is True
    frame = payload["mesh"] if can_use_mesh else payload["local"]
    if tool == "ops-man":
        frame = adapters.adapt_bytes(tool, encode(frame))["view"]
    return {"evidence": "fixture", "viewer": tool, "origin": "mesh" if can_use_mesh else "local",
            "summary": summarize(frame)}


def simulate(args: argparse.Namespace) -> dict:
    payload = produce(args)
    viewers = {}
    for tool in args.viewer if args.viewer is not None else VIEWERS:
        run = subprocess.run([sys.executable, "-B", str(Path(__file__).resolve()), "view", tool],
                             input=encode(payload), capture_output=True, check=False)
        if run.returncode != 0:
            raise ValueError(f"fixture reader {tool} could not process the producer snapshot")
        viewers[tool] = json.loads(run.stdout)
    return {"producer": payload, "viewers": viewers}


def add_source_args(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--source", action="append", default=[], metavar="PROVIDER=PATH")
    parser.add_argument("--without", action="append", choices=PROVIDERS, default=[])
    parser.add_argument("--participants", type=Path)
    parser.add_argument("--mesh-major", type=int, default=1)
    parser.add_argument("--no-mesh", action="store_true")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    add_source_args(commands.add_parser("produce", help="emit one independent producer snapshot"))
    viewer = commands.add_parser("view", help="read a producer snapshot from stdin")
    viewer.add_argument("tool", choices=VIEWERS)
    simulation = commands.add_parser("simulate", help="run producer and fixture reader processes")
    add_source_args(simulation)
    simulation.add_argument("--viewer", action="append", choices=VIEWERS)
    args = parser.parse_args()
    try:
        if args.command == "produce":
            result = produce(args)
        elif args.command == "view":
            result = view(args.tool, decode._parse_json_strict(sys.stdin.buffer.read(decode.MAX_FRAME_BYTES + 2)))
        else:
            result = simulate(args)
        sys.stdout.buffer.write(encode(result) + b"\n")
    except (OSError, ValueError, KeyError, TypeError, AttributeError, decode.DecodeError) as exc:
        print(f"invalid fleet fixture: {exc}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
