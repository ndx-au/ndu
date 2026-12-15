#!/usr/bin/env python3
"""Drive and check deterministic fake-clock Mesh v1 impairment scenarios."""

from __future__ import annotations

import argparse
import hashlib
import heapq
import itertools
import json
import random
import sys
import uuid
from collections import Counter
from pathlib import Path

from decode import DecodeError, decode_summary_frame
from fake_peer import LatestOnlyQueue, compute_backoff_sequence, load_limits
from fleet_fixture import VIEWERS, view

ROOT = Path(__file__).resolve().parent
PROFILES = ROOT / "fixtures/p08-profiles.json"
VECTOR = ROOT / "fixtures/p07/five-second-sampling.ndjson"
SUMMARY = ROOT / "examples/summary.json"
PATHS = ("healthy", "impaired")
DIRECTIONS = ("request", "response")
STAGES = ("startup", "telemetry", "discovery", "keepalives", "reconnect")
PACKET_BYTES = 128
CADENCE_MS = 5000
DURATION_MS = 600_000


def encoded(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode() + b"\n"


def strict_json(data):
    def object_pairs(pairs):
        result = dict(pairs)
        if len(pairs) != len(result):
            raise ValueError("duplicate JSON field")
        return result

    return json.loads(data, object_pairs_hook=object_pairs)


def load_profiles(path):
    document = strict_json(path.read_bytes())
    if not isinstance(document, dict) or set(document) != {"version", "profiles"}:
        raise ValueError("invalid profile document")
    if type(document["version"]) is not int or document["version"] != 1:
        raise ValueError("unsupported profile version")
    profiles = document["profiles"]
    if not isinstance(profiles, dict) or set(profiles) != {"clean", "constrained"}:
        raise ValueError("expected exactly clean and constrained profiles")
    for profile in profiles.values():
        if not isinstance(profile, dict) or set(profile) != {"rate_kbit_s", "rtt_ms", "loss_percent", "outage"}:
            raise ValueError("incomplete or unknown profile fields")
        for field, low, high in (("rate_kbit_s", 1, 1_000_000), ("rtt_ms", 0, 10_000), ("loss_percent", 0, 2)):
            if type(profile[field]) is not int or not low <= profile[field] <= high:
                raise ValueError(f"out-of-range {field}")
        if profile["rtt_ms"] % 2 or profile["loss_percent"] not in (0, 2):
            raise ValueError("unsupported asymmetric RTT split or loss schedule")
    clean, constrained = profiles["clean"], profiles["constrained"]
    if clean != {"rate_kbit_s": 1_000_000, "rtt_ms": 0, "loss_percent": 0, "outage": None}:
        raise ValueError("clean profile mismatch")
    outage = constrained["outage"]
    if not isinstance(outage, dict) or set(outage) != {"path", "start_ms", "duration_ms"}:
        raise ValueError("constrained profile missing outage")
    if any(type(outage[key]) is not int for key in ("start_ms", "duration_ms")):
        raise ValueError("outage times must be integers")
    if constrained != {
        "rate_kbit_s": 256, "rtt_ms": 600, "loss_percent": 2,
        "outage": {"path": "impaired", "start_ms": 60_000, "duration_ms": 90_000},
    }:
        raise ValueError("constrained profile must use 256 kbit/s, 600 ms RTT, 2% loss and a 90 s outage")
    return profiles


def scenario_profile(profiles, scenario):
    if scenario == "disabled":
        return profiles["clean"]
    if scenario not in profiles:
        raise ValueError("unknown profile")
    return profiles[scenario]


def serialization_ms(size, rate):
    # 1 decimal kbit/s = 1 bit/ms. Round each packet's transmission up to 1 ms.
    return (size * 8 + rate - 1) // rate


def outage_overlaps(outage, path, begin, end):
    return (outage is not None and outage["path"] == path
            and begin < outage["start_ms"] + outage["duration_ms"]
            and end >= outage["start_ms"])


def loss_generator(seed, path, direction):
    # One independently seeded drop position per complete 50-packet block.
    rng = random.Random(f"{seed}/{path}/{direction}")
    while True:
        selected = rng.randrange(50)
        yield from (position == selected for position in range(50))


class Clock:
    def __init__(self):
        self.now = 0
        self.pending = []
        self.order = itertools.count()

    def schedule(self, when, callback, *args):
        heapq.heappush(self.pending, (when, next(self.order), callback, args))

    def run(self):
        while self.pending:
            self.now, _, callback, args = heapq.heappop(self.pending)
            callback(*args)


class Link:
    def __init__(self, path, profile, seed, clock, trace):
        self.path = path
        self.profile = profile
        self.clock = clock
        self.trace = trace
        self.ready = dict.fromkeys(DIRECTIONS, 0)
        self.loss = {direction: loss_generator(seed, path, direction) for direction in DIRECTIONS}

    def send(self, stage, direction, payload, received=None):
        packets = []
        for offset in range(0, len(payload), PACKET_BYTES):
            size = len(payload[offset:offset + PACKET_BYTES])
            start = max(self.clock.now, self.ready[direction])
            finish = start + serialization_ms(size, self.profile["rate_kbit_s"])
            self.ready[direction] = finish
            arrival = finish + self.profile["rtt_ms"] // 2
            selected = next(self.loss[direction])
            if outage_overlaps(self.profile["outage"], self.path, start, arrival):
                outcome = "outage"
            elif self.profile["loss_percent"] and selected:
                outcome = "loss"
            else:
                outcome = "arrived"
            packets.append([size, start, finish, arrival, outcome])
        row = {
            "id": len(self.trace), "path": self.path, "stage": stage, "direction": direction,
            "queued_ms": self.clock.now, "packets": packets,
        }
        self.trace.append(row)
        if received is not None:
            self.clock.schedule(packets[-1][3], received, row, payload)


def arrived(row):
    return all(packet[4] == "arrived" for packet in row["packets"])


def round_trip(link, stage, request, response, complete=None):
    def answer(row, _payload):
        if arrived(row):
            link.send(stage, "response", response,
                      None if complete is None else lambda reply, _: complete(arrived(reply)))
        elif complete is not None:
            complete(False)

    link.send(stage, "request", request, answer)


class Peer:
    def __init__(self, name, link, clock, vector, limits, seed):
        self.name = name
        self.link = link
        self.clock = clock
        self.vector = vector
        self.limits = limits
        self.seed = seed
        self.peer_id = str(uuid.uuid5(uuid.NAMESPACE_URL, f"ndu-p08/{seed}/{name}"))
        self.session = None
        self.generation = 0
        self.sequence = 0
        self.connected = False
        self.latest = LatestOnlyQueue()
        self.deliveries = []
        self.retries = []
        self.transitions = []
        self.backoff = self.retry_delays()

    def retry_delays(self):
        return iter(compute_backoff_sequence(
            self.seed, 24, self.limits["reconnect_base_ms"], self.limits["reconnect_cap_ms"],
        ))

    def disconnect(self):
        self.connected = False
        self.transitions.append([self.clock.now, "disconnected"])
        self.backoff = self.retry_delays()
        self.schedule_retry()

    def schedule_retry(self):
        delay = next(self.backoff)
        if self.clock.now + delay < DURATION_MS:
            self.retries.append([self.clock.now, delay, self.clock.now + delay])
            self.clock.schedule(self.clock.now + delay, self.connect, "reconnect")

    def connect(self, stage):
        request = encoded({"op": "subscribe", "version": 1, "peer": self.peer_id})
        response = encoded({"op": "subscribed", "version": 1, "peer": self.peer_id})
        round_trip(self.link, stage, request, response, self.connected_result)

    def connected_result(self, success):
        if not success:
            self.schedule_retry()
            return
        self.connected = True
        self.latest.pop_latest()
        self.generation += 1
        self.session = str(uuid.uuid5(uuid.UUID(self.peer_id), str(self.generation)))
        self.sequence = 0
        self.transitions.append([self.clock.now, "connected"])

    def sample(self):
        if self.clock.now % 30_000 == 0:
            round_trip(self.link, "discovery", encoded({"op": "probe"}), encoded({"op": "announce"}))
        if self.connected:
            round_trip(self.link, "keepalives", encoded({"op": "ping"}), encoded({"op": "pong"}))
        frame = dict(self.vector, peer=self.peer_id, session=self.session, seq=self.sequence)
        self.latest.push(encoded(frame))
        if self.connected:
            self.sequence += 1
            self.link.send("telemetry", "response", self.latest.pop_latest(), self.receive)

    def receive(self, row, payload):
        if not arrived(row) or self.clock.now >= DURATION_MS:
            return
        decode_summary_frame(payload)
        self.deliveries.append({
            "id": row["id"], "sample_ms": row["queued_ms"], "arrival_ms": self.clock.now,
            "frame": json.loads(payload),
        })

    def report(self):
        return {
            "deliveries": self.deliveries, "retries": self.retries, "transitions": self.transitions,
            "queue_peak": self.latest.peak_depth, "superseded": self.latest.dropped_superseded,
        }


def input_digests():
    paths = (VECTOR, SUMMARY, ROOT / "fixtures/index.json", ROOT / "schema/limits.json",
             ROOT / "fake_peer.py", ROOT / "fleet_fixture.py", ROOT / "decode.py")
    return {str(path.relative_to(ROOT)): hashlib.sha256(path.read_bytes()).hexdigest() for path in paths}


def build_report(profiles, scenario, seed):
    profile = scenario_profile(profiles, scenario)
    trace = []
    clock = Clock()
    limits = load_limits()
    if limits["sample_interval_ms"] != CADENCE_MS:
        raise ValueError("P07 sampling cadence changed")
    vector = json.loads(VECTOR.read_bytes().splitlines()[0])
    vector["providers"] = json.loads(SUMMARY.read_bytes())["providers"]
    decode_summary_frame(encoded(vector))
    peers = {}
    if scenario != "disabled":
        for name in PATHS:
            peers[name] = Peer(name, Link(name, profile, seed, clock, trace), clock, vector, limits, seed)
            clock.schedule(0, peers[name].connect, "startup")
        if profile["outage"] is not None:
            outage = profile["outage"]
            clock.schedule(outage["start_ms"], peers[outage["path"]].disconnect)
        for when in range(CADENCE_MS, DURATION_MS, CADENCE_MS):
            for peer in peers.values():
                clock.schedule(when, peer.sample)
        clock.run()
    peer_reports = {name: peer.report() for name, peer in peers.items()}
    report = {
        "version": 1, "evidence": "simulation", "profile": scenario, "settings": profile,
        "profile_version": 1, "profile_sha256": hashlib.sha256(encoded(profiles)).hexdigest(),
        "seed": seed, "cadence_ms": CADENCE_MS, "duration_ms": DURATION_MS,
        "input_sha256": input_digests(), "trace": trace, "peers": peer_reports,
        "outage_events": [] if profile["outage"] is None else [
            ["link-down", profile["outage"]["path"], profile["outage"]["start_ms"]],
            ["link-up", profile["outage"]["path"], profile["outage"]["start_ms"] + profile["outage"]["duration_ms"]],
        ],
        "pending_workers": len(clock.pending),
    }
    report["metrics"] = metrics(report)
    return report


def percentiles(values):
    values = sorted(values)
    if not values:
        return {}
    return {f"p{pct}": values[(len(values) * pct + 99) // 100 - 1] for pct in (50, 95, 99)}


def link_bytes(report):
    totals = {
        path: {stage: dict.fromkeys(DIRECTIONS, 0) for stage in STAGES} for path in PATHS
    }
    packet_counts = {
        path: {direction: dict.fromkeys(("arrived", "loss", "outage"), 0) for direction in DIRECTIONS}
        for path in PATHS
    }
    for row in report["trace"]:
        for size, start, _finish, _arrive, outcome in row["packets"]:
            if start < DURATION_MS:
                totals[row["path"]][row["stage"]][row["direction"]] += size
                packet_counts[row["path"]][row["direction"]][outcome] += 1
    return totals, packet_counts


def freshness(deliveries, limits):
    states = []
    latest = None
    next_delivery = iter(deliveries)
    upcoming = next(next_delivery, None)
    for when in range(CADENCE_MS, DURATION_MS, CADENCE_MS):
        while upcoming is not None and upcoming["arrival_ms"] <= when:
            latest = upcoming
            upcoming = next(next_delivery, None)
        if latest is not None:
            provider = latest["frame"]["providers"]["ops-mon"]
            age = provider["age_ms"] + when - latest["sample_ms"]
            state = ("expired" if age > limits["expiry_after_ms"]
                     else "stale" if age > limits["stale_after_ms"] else "fresh")
            if not states or states[-1][1] != state:
                states.append([when, state])
    return states


def metrics(report):
    limits = load_limits()
    totals, counts = link_bytes(report)
    peers = {}
    for path, peer in report["peers"].items():
        deliveries = peer["deliveries"]
        ages = [
            entry["arrival_ms"] - entry["sample_ms"] + entry["frame"]["providers"]["ops-mon"]["age_ms"]
            for entry in deliveries
        ]
        stats = {
            "delivered_samples": len(deliveries), "missed_samples": DURATION_MS // CADENCE_MS - 1 - len(deliveries),
            "delivery_age_ms": percentiles(ages), "freshness": freshness(deliveries, limits),
        }
        if deliveries:
            frame = deliveries[-1]["frame"]
            payload = {"local": frame, "mesh": frame, "viewer_mesh_allowed": dict.fromkeys(VIEWERS, True)}
            stats["viewers"] = {tool: view(tool, payload)["summary"] for tool in VIEWERS}
        peers[path] = stats
    outage = report["settings"]["outage"]
    if outage is not None:
        restored = outage["start_ms"] + outage["duration_ms"]
        recovered = next((row for row in report["peers"][outage["path"]]["deliveries"]
                          if row["sample_ms"] >= restored), None)
        peers[outage["path"]]["recovery_ms"] = None if recovered is None else recovered["arrival_ms"] - restored
    return {
        "startup_bytes": {path: totals[path]["startup"] for path in PATHS},
        "steady_bytes": {path: {stage: directions for stage, directions in totals[path].items() if stage != "startup"}
                         for path in PATHS},
        "packet_counts": counts, "peers": peers, "process_cpu_ms": None, "process_rss_bytes": None,
    }


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_packets(report, profile):
    ready = Counter()
    loss = {(path, direction): loss_generator(report["seed"], path, direction)
            for path in PATHS for direction in DIRECTIONS}
    for index, row in enumerate(report["trace"]):
        key = (row["path"], row["direction"])
        require(key in loss and row["stage"] in STAGES and row["id"] == index, "unexpected transport event")
        require(row["packets"] and 0 <= row["queued_ms"] < DURATION_MS, "invalid message boundary")
        for packet_index, (size, start, finish, arrival, outcome) in enumerate(row["packets"]):
            require(0 < size <= PACKET_BYTES and (
                packet_index == len(row["packets"]) - 1 or size == PACKET_BYTES
            ), "packetization mismatch")
            expected_start = max(ready[key], row["queued_ms"])
            require(start == expected_start and finish == start + serialization_ms(size, profile["rate_kbit_s"]),
                    "rate serialization mismatch")
            require(arrival - finish == profile["rtt_ms"] // 2, "RTT propagation mismatch")
            ready[key] = finish
            selected = next(loss[key])
            expected = "arrived"
            if outage_overlaps(profile["outage"], row["path"], start, arrival):
                expected = "outage"
            elif profile["loss_percent"] and selected:
                expected = "loss"
            require(outcome == expected, "loss or outage event mismatch")


def check_deliveries(report, path, peer, limits):
    observed = peer["deliveries"]
    expected = [
        row for row in report["trace"] if row["path"] == path and row["stage"] == "telemetry"
        and arrived(row) and row["packets"][-1][3] < DURATION_MS
    ]
    require([row["id"] for row in observed] == [row["id"] for row in expected], f"{path} delivery trace mismatch")
    transitions = peer["transitions"]
    connected = [time for time, state in transitions if state == "connected"]
    rng_delays = iter(compute_backoff_sequence(
        report["seed"], 24, limits["reconnect_base_ms"], limits["reconnect_cap_ms"],
    ))
    down = [time for time, state in transitions if state == "disconnected"]
    outage = report["settings"]["outage"]
    expected_down = [outage["start_ms"]] if outage is not None and outage["path"] == path else []
    require(down == expected_down, f"{path} disconnect transition mismatch")
    handshake_arrivals = [
        row["packets"][-1][3] for row in report["trace"] if row["path"] == path
        and row["stage"] in ("startup", "reconnect") and row["direction"] == "response" and arrived(row)
    ]
    require(connected == handshake_arrivals, f"{path} unobserved connection transition")
    samples = [row["sample_ms"] for row in observed]
    require(samples == sorted(set(samples)), f"{path} duplicate or reordered sample time")
    for scheduled, actual, attempt in peer["retries"]:
        if scheduled in down:
            rng_delays = iter(compute_backoff_sequence(
                report["seed"], 24, limits["reconnect_base_ms"], limits["reconnect_cap_ms"],
            ))
        require(actual == next(rng_delays) and attempt == scheduled + actual, "retry backoff or jitter mismatch")
    retry_events = [row["queued_ms"] for row in report["trace"]
                    if row["path"] == path and row["stage"] == "reconnect" and row["direction"] == "request"]
    require(retry_events == [attempt for _, _, attempt in peer["retries"]], "reconnect traffic mismatch")
    fixture_providers = json.loads(SUMMARY.read_bytes())["providers"]
    for delivery, row in zip(observed, expected, strict=True):
        sample = row["queued_ms"]
        generation = sum(time <= sample for time in connected)
        if generation:
            start = (connected[generation - 1] + CADENCE_MS - 1) // CADENCE_MS * CADENCE_MS
            start = max(start, CADENCE_MS)
        peer_id = str(uuid.uuid5(uuid.NAMESPACE_URL, f"ndu-p08/{report['seed']}/{path}"))
        frame = delivery["frame"]
        require(generation and delivery["sample_ms"] == sample and sample % CADENCE_MS == 0
                and delivery["arrival_ms"] == row["packets"][-1][3]
                and frame["peer"] == peer_id and frame["session"] == str(uuid.uuid5(uuid.UUID(peer_id), str(generation)))
                and frame["seq"] == (sample - start) // CADENCE_MS
                and frame["providers"] == fixture_providers,
                f"{path} stale or duplicate delivery")
        decode_summary_frame(encoded(frame))
    require(observed and peer["queue_peak"] == limits["max_queue_depth"], f"{path} missing samples or queue bound")


def verify(report, profiles):
    scenario = report["profile"]
    profile = scenario_profile(profiles, scenario)
    require(report["version"] == 1 and report["profile_version"] == 1 and report["evidence"] == "simulation"
            and report["settings"] == profile
            and report["profile_sha256"] == hashlib.sha256(encoded(profiles)).hexdigest()
            and report["input_sha256"] == input_digests()
            and report["cadence_ms"] == CADENCE_MS and report["duration_ms"] == DURATION_MS
            and type(report["seed"]) is int, "trace profile or workload mismatch")
    require(report["pending_workers"] == 0, "scheduled workers remain")
    if scenario == "disabled":
        require(not report["trace"] and not report["peers"] and not report["outage_events"], "disabled transport emitted events")
        require(report["metrics"] == metrics(report), "disabled report accounting mismatch")
        return
    outage = profile["outage"]
    expected_outage = [] if outage is None else [
        ["link-down", outage["path"], outage["start_ms"]],
        ["link-up", outage["path"], outage["start_ms"] + outage["duration_ms"]],
    ]
    require(report["outage_events"] == expected_outage, "outage schedule mismatch")
    check_packets(report, profile)
    require(set(report["peers"]) == set(PATHS), "missing peer path")
    limits = load_limits()
    for path, peer in report["peers"].items():
        check_deliveries(report, path, peer, limits)
    measured = metrics(report)
    require(report["metrics"] == measured, "traffic or observation accounting mismatch")
    if outage is not None:
        down, up = expected_outage[0][2], expected_outage[1][2]
        healthy = [row["arrival_ms"] for row in report["peers"]["healthy"]["deliveries"]]
        impaired = report["peers"][outage["path"]]["deliveries"]
        before = [row for row in impaired if row["arrival_ms"] < down]
        after = [row for row in impaired if row["sample_ms"] >= up]
        require(before and not any(down <= row["arrival_ms"] < up for row in impaired),
                "impaired path delivered during its outage")
        if after:
            require(before[-1]["frame"]["session"] != after[0]["frame"]["session"],
                    "recovery reused the retired session")
        during = [when for when in healthy if down <= when < up]
        gaps = [later - earlier for earlier, later in itertools.pairwise([down, *during, up])]
        require(during and max(gaps) <= 3 * CADENCE_MS, "healthy peer stopped during outage")
        stalled = measured["peers"][outage["path"]]
        require({"stale", "expired"} <= {state for _, state in stalled["freshness"]}, "outage freshness states missing")
        recovered = stalled["recovery_ms"]
        require(recovered is not None and recovered <= limits["reconnect_cap_ms"] + 2 * CADENCE_MS,
                "recovery exceeded reconnect cap plus two samples")
    else:
        require(all(value["missed_samples"] == 0 for value in measured["peers"].values()), "clean baseline missed samples")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--profiles", type=Path, default=PROFILES)
    commands = parser.add_subparsers(dest="command", required=True)
    run = commands.add_parser("run", help="run one profile on a fake clock")
    run.add_argument("profile", choices=("clean", "constrained", "disabled"))
    run.add_argument("--seed", type=int, default=42)
    check = commands.add_parser("check", help="validate a recorded trace using the same acceptance check")
    check.add_argument("trace", type=Path)
    args = parser.parse_args()
    try:
        profiles = load_profiles(args.profiles)
        if args.command == "run":
            report = build_report(profiles, args.profile, args.seed)
        else:
            report = strict_json(args.trace.read_bytes())
        verify(report, profiles)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, StopIteration, DecodeError) as exc:
        print(f"impairment check failed: {exc}", file=sys.stderr)
        return 2
    if args.command == "run":
        sys.stdout.buffer.write(encoded(report))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
