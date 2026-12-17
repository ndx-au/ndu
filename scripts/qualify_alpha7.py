#!/usr/bin/env python3
"""Offline P37 evidence review. Never contacts a host or changes an installation."""
import argparse
import hashlib
import itertools
import json
import math
from pathlib import Path
import re
import sys

from release_layout import BUNDLES, HOSTS

REVISION = "dea566bc997cd7e8756dadaeba5e23b674bcea74"
MARKER_SHA = "6b9758f0ed45a64826234da03133f94fd9d45c367f447a7c0f06a1c3d6085d95"
NAMES = sum(BUNDLES.values(), ())
PAIRS = tuple(a + ">" + b for a, b in itertools.permutations("ABCD", 2))
TRANSPORTS = ("lan", "tailnet")
READINESS = ("approved", "physical", "manager_verified", "provider_verified",
             "baseline_recorded", "consent_verified", "route_verified")
CONTROLS = ("isolated_transport", "normal_launch", "withdrawal", "expiry",
            "restart_recovery", "standalone_silent", "disabled_silent",
            "shutdown", "policy_restored")
LIMITS = ("age_ms", "cpu_points", "memory_bytes")


def unique(pairs):
    data = {}
    for key, value in pairs:
        if key in data:
            raise ValueError("duplicate JSON field")
        data[key] = value
    return data


def read(path):
    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def candidate_pin(path):
    """Trust this operator-supplied record separately from collected evidence."""
    pin = read(path)
    if (not isinstance(pin, dict)
            or set(pin) != {"schema", "revision", "marker_sha256", "targets"}
            or pin["schema"] != "ndu-trial-v1"
            or not re.fullmatch("[0-9a-f]{40}", pin["revision"])
            or pin["revision"] == REVISION
            or not re.fullmatch("[0-9a-f]{64}", pin["marker_sha256"])
            or not isinstance(pin["targets"], list)
            or not pin["targets"]
            or len(set(pin["targets"])) != len(pin["targets"])
            or not set(pin["targets"]).issubset(HOSTS)):
        raise ValueError("invalid candidate pin")
    return pin


def inventory(marker, pin=None):
    raw = marker.read_bytes()
    if hashlib.sha256(raw).hexdigest() != (pin["marker_sha256"] if pin else MARKER_SHA):
        raise ValueError("wrong alpha.7 artifact inventory")
    data = json.loads(raw, object_pairs_hook=unique)
    if pin:
        expected = {f"{name}-{host}" for name in NAMES for host in pin["targets"]}
        if (set(data) != {"revision", "assets"} or data["revision"] != pin["revision"]
                or not isinstance(data["assets"], dict) or set(data["assets"]) != expected
                or any(not re.fullmatch("[0-9a-f]{64}", digest)
                       for digest in data["assets"].values())):
            raise ValueError("incomplete or mixed trial inventory")
    return data["assets"]


def fingerprints(directory):
    result = {}
    for name in NAMES:
        with (directory / name).open("rb") as f:
            result[name] = hashlib.file_digest(f, "sha256").hexdigest()
    return result


def template(revision=REVISION):
    sample = dict.fromkeys(("age_ms", "cpu", "reference_cpu", "memory_bytes",
                            "reference_memory_bytes", "sequence"))
    row = dict.fromkeys(("observed_at_ms", "transport", "discovery_ms", "connected_ms", "first_ms",
                         "interface_bytes", "payload_bytes"))
    row["samples"] = [sample, sample.copy()]
    participant = dict.fromkeys((*READINESS, "target", "digests", "lan_identity",
                                 "inbound_ready", "native_guard_verified"))
    return {
        "revision": revision, "source": "unverified", "limits": dict.fromkeys(LIMITS),
        "participants": dict.fromkeys("ABCD", participant),
        "runs": {t: [{"cycle": 1, "start_ms": None, "end_ms": None, "controls": dict.fromkeys(CONTROLS),
                      "paths": dict.fromkeys(PAIRS, row)}] for t in TRANSPORTS},
    }


def number(v):
    return type(v) in (int, float) and math.isfinite(v) and v >= 0


def integer(v):
    return type(v) is int and v >= 0


def path_failure(row, transport, limits):
    if not isinstance(row, dict):
        return "missing"
    if row.get("failure") in ("connect_timeout", "read_timeout"):
        return row["failure"]
    if "failure" in row or row.get("transport") != transport:
        return "failed_or_wrong_transport"
    times = [row.get(k) for k in ("discovery_ms", "connected_ms", "first_ms")]
    if not all(map(number, times)) or times != sorted(times):
        return "timing"
    wire, payload = row.get("interface_bytes"), row.get("payload_bytes")
    if not integer(wire) or not integer(payload) or not 0 < payload <= wire:
        return "traffic"
    samples = row.get("samples")
    if not isinstance(samples, list) or len(samples) < 2:
        return "missing_refresh"
    last = -1
    for s in samples:
        if not isinstance(s, dict) or not integer(s.get("sequence")) or s["sequence"] <= last:
            return "replay"
        last = s["sequence"]
        if not number(s.get("age_ms")) or s["age_ms"] >= limits["age_ms"]:
            return "stale_or_missing"
        for key, tolerance in (("cpu", "cpu_points"), ("memory_bytes", "memory_bytes")):
            v, ref = s.get(key), s.get("reference_" + key)
            valid = integer if key == "memory_bytes" else number
            if not valid(v) or not valid(ref) or (key == "cpu" and max(v, ref) > 100):
                return "invalid_" + key
            if abs(v - ref) > limits[tolerance]:
                return "disagreement_" + key
    for key in ("cpu", "memory_bytes"):
        if len({sample[key] for sample in samples}) < 2:
            return "unchanged_" + key
    return None


def review(doc, assets, approved_limits, revision=REVISION, targets=HOSTS):
    gaps = []
    if doc.get("revision") != revision or doc.get("source") != "physical":
        gaps.append("physical_source_or_revision")
    limits = doc.get("limits")
    if (not isinstance(limits, dict) or not all(number(limits.get(k)) for k in LIMITS)
            or not 0 < limits["age_ms"] <= 10000 or limits["cpu_points"] > 100):
        gaps.append("invalid_limits")
        limits = None
    if (not isinstance(approved_limits, dict) or limits != approved_limits
            or not all(number(approved_limits.get(k)) for k in LIMITS)):
        gaps.append("unapproved_limits")
    people = doc.get("participants")
    if not isinstance(people, dict) or set(people) != set("ABCD"):
        gaps.append("participants")
        people = {}
    for label, person in people.items():
        target = person.get("target")
        if target not in targets or person.get("digests") != {
                name: assets[f"{name}-{target}"] for name in NAMES}:
            gaps.append(label + ".binary_mismatch")
        for key in (*READINESS, "lan_identity", "inbound_ready", "native_guard_verified"):
            if person.get(key) is not True:
                gaps.append(f"{label}.{key}")
    runs = doc.get("runs", {})
    if set(runs) != set(TRANSPORTS):
        gaps.append("transport_set")
    summary = {}
    windows = []
    for transport in TRANSPORTS:
        streak = 0
        failures = []
        cycles = runs.get(transport, [])
        if not isinstance(cycles, list):
            raise ValueError("invalid cycle list")
        previous_end = 0
        for index, run in enumerate(cycles, 1):
            if not integer(run.get("cycle")) or run["cycle"] != index:
                raise ValueError("cycles must be contiguous starting at one")
            start, end = run.get("start_ms"), run.get("end_ms")
            window_ok = integer(start) and integer(end) and previous_end < start < end
            if window_ok:
                windows.append((start, end))
                previous_end = end
            else:
                gaps.append(f"{transport}.{index}.invalid_window")
            paths = run.get("paths", {})
            reasons = [k for k in CONTROLS if run.get("controls", {}).get(k) is not True]
            if "policy_restored" in reasons:
                gaps.append(f"{transport}.{index}.restoration_unverified")
            if set(paths) != set(PAIRS):
                reasons.append("pair_set")
            if limits:
                for pair in PAIRS:
                    row = paths.get(pair)
                    why = path_failure(row, transport, limits)
                    stamp = row.get("observed_at_ms") if isinstance(row, dict) else None
                    if not why and (not window_ok or not integer(stamp)
                                    or not start <= stamp <= end
                                    or row["first_ms"] > end - stamp):
                        why = "outside_cycle"
                    if why:
                        reasons.append(pair + "." + why)
            else:
                reasons.append("limits")
            if reasons:
                failures.append({"cycle": index, "reasons": reasons})
                streak = 0
            else:
                streak += 1
        summary[transport] = {"cycles": len(cycles), "streak": streak, "failures": failures}
        if streak < 10:
            gaps.append(transport + ".streak")
    windows.sort()
    if any(left[1] >= right[0] for left, right in zip(windows, windows[1:])):
        gaps.append("overlapping_transport_windows")
    return {"revision": revision, "status": "hold" if gaps else "ready_for_review",
            "gaps": gaps, "transports": summary}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--template", action="store_true")
    group.add_argument("--bin-dir", type=Path, help="hash installed executables without running them")
    group.add_argument("--evidence", type=Path)
    parser.add_argument("--candidate", type=Path, help="independently trusted private trial pin")
    parser.add_argument("--marker", type=Path, help="verified ndu-consolidated-v1.json")
    parser.add_argument("--approved-limits", type=Path,
                        help="separate JSON record of preapproved tolerances")
    args = parser.parse_args()
    try:
        if args.candidate and args.bin_dir:
            parser.error("--bin-dir computes local hashes independently of any candidate")
        pin = candidate_pin(args.candidate) if args.candidate else None
        revision = pin["revision"] if pin else REVISION
        targets = pin["targets"] if pin else HOSTS
        if args.template:
            report = template(revision)
            for transport in TRANSPORTS:
                first = report["runs"][transport][0]
                report["runs"][transport] = [dict(first, cycle=n) for n in range(1, 11)]
        elif args.bin_dir:
            report = fingerprints(args.bin_dir)
        else:
            if not args.marker:
                parser.error("--evidence requires --marker")
            limits = read(args.approved_limits) if args.approved_limits else None
            report = review(read(args.evidence), inventory(args.marker, pin), limits,
                            revision, targets)
    except (OSError, KeyError, ValueError, AttributeError, TypeError, OverflowError, RecursionError):
        print("Invalid or unreadable input. Check file paths, inventory and evidence format.",
              file=sys.stderr)
        return 2
    print(json.dumps(report, indent=2, allow_nan=False))
    return 1 if report.get("status") == "hold" else 0


if __name__ == "__main__":
    sys.exit(main())
