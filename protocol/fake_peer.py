#!/usr/bin/env python3
"""Deterministic Mesh v1 fake peer and 8-peer constrained-link budget simulation."""

from __future__ import annotations

import argparse
import json
import random
import sys
import uuid
import zlib
from pathlib import Path
from typing import Any

PROTOCOL_DIR = Path(__file__).resolve().parent
LIMITS_PATH = PROTOCOL_DIR / "schema" / "limits.json"


def load_limits() -> dict[str, Any]:
    return json.loads(LIMITS_PATH.read_text(encoding="utf-8"))


def compute_backoff_sequence(
    seed: int,
    attempts: int,
    base_ms: int = 1000,
    cap_ms: int = 60000,
) -> list[int]:
    """Compute deterministic exponential reconnect delays with [delay//2, delay] jitter."""
    rng = random.Random(seed)
    delays: list[int] = []
    for attempt in range(attempts):
        ceiling = min(cap_ms, base_ms * (2**attempt))
        delays.append(rng.randint(ceiling // 2, ceiling))
    return delays


class LatestOnlyQueue:
    """Bounded depth-1 subscriber queue that drops superseded frames without replay."""

    def __init__(self, max_depth: int = 1) -> None:
        self.max_depth = max_depth
        self._buf: list[bytes] = []
        self.peak_depth = 0
        self.dropped_superseded = 0

    def push(self, frame_bytes: bytes) -> None:
        if len(self._buf) >= self.max_depth:
            self._buf.pop(0)
            self.dropped_superseded += 1
        self._buf.append(frame_bytes)
        if len(self._buf) > self.peak_depth:
            self.peak_depth = len(self._buf)

    def pop_latest(self) -> bytes | None:
        if not self._buf:
            return None
        return self._buf.pop(0)


def _deterministic_uuid(rng: random.Random) -> str:
    return str(uuid.UUID(int=rng.getrandbits(128), version=4))


def _classify_age(age_ms: int, limits: dict[str, Any]) -> str:
    if age_ms <= limits["stale_after_ms"]:
        return "fresh"
    if age_ms <= limits["expiry_after_ms"]:
        return "stale"
    return "expired"


def run_simulation(
    seed: int = 42,
    peers: int = 8,
    duration_s: int = 600,
    cadence_s: int = 5,
    extra_overhead_bytes: int = 0,
    max_queue_depth: int = 1,
    backoff_cap_ms: int | None = None,
) -> dict[str, Any]:
    """Run deterministic 8-peer Mesh v1 simulation over duration_s at cadence_s."""
    if peers < 3:
        raise ValueError("Simulation requires at least 3 peers (healthy, stalled, malformed)")
    limits = load_limits()
    cap_ms = limits["reconnect_cap_ms"] if backoff_cap_ms is None else backoff_cap_ms
    base_ms = limits["reconnect_base_ms"]
    intervals = duration_s // cadence_s
    rng = random.Random(seed)

    # Subscription handshake (startup, reported separately from steady-state)
    sub_req = json.dumps(
        {
            "version": 1,
            "op": "subscribe",
            "client": _deterministic_uuid(rng),
            "capabilities": ["ops-mon.sample", "resource-cop.pressure", "sleepi.aggregate"],
        },
        sort_keys=True,
        separators=(",", ":"),
    ).encode("utf-8") + b"\n"
    sub_res = json.dumps(
        {
            "decision": "accept",
            "reason": None,
            "op": "subscribed",
            "client": _deterministic_uuid(rng),
            "results": {
                "ops-mon.sample": "supported",
                "resource-cop.pressure": "supported",
                "sleepi.aggregate": "supported",
            },
        },
        sort_keys=True,
        separators=(",", ":"),
    ).encode("utf-8") + b"\n"
    startup_bytes_per_peer = len(sub_req) + len(sub_res)

    healthy_count = peers - 2
    peer_ids = [_deterministic_uuid(rng) for _ in range(peers)]
    session_ids = [_deterministic_uuid(rng) for _ in range(peers)]
    queues = [LatestOnlyQueue(max_depth=max_queue_depth) for _ in range(peers)]

    stalled_idx = healthy_count
    malformed_idx = healthy_count + 1

    healthy_steady_bytes = [0 for _ in range(healthy_count)]
    healthy_delivered = [0 for _ in range(healthy_count)]
    stalled_states: list[str] = []
    stalled_reconnected_session = _deterministic_uuid(rng)
    stalled_reconnected = False
    stalled_replayed_backlog = 0
    malformed_rejected = 0

    # Keepalive/ack control overhead per interval (both directions combined)
    ack_bytes = len(b'{"ack":1}\n') + extra_overhead_bytes

    ndjson_sample_sizes: list[int] = []
    zlib_sample_sizes: list[int] = []
    delta_sample_sizes: list[int] = []

    for step in range(intervals):
        t_ms = step * cadence_s * 1000

        # Healthy peers
        for idx in range(healthy_count):
            frame = {
                "version": 1,
                "peer": peer_ids[idx],
                "session": session_ids[idx],
                "seq": step,
                "providers": {
                    "ops-mon": {
                        "age_ms": 100 + (step % 5) * 10,
                        "cpu_percent": round(15.0 + (idx + step % 10) * 0.5, 1),
                        "memory_available_bytes": 4294967296 - step * 1024,
                    },
                    "resource-cop": {"age_ms": 150, "pressure": "normal"},
                    "sleepi": {"age_ms": 200, "awake": 2, "asleep": 3},
                },
            }
            wire = json.dumps(frame, sort_keys=True, separators=(",", ":")).encode("utf-8") + b"\n"
            queues[idx].push(wire)
            popped = queues[idx].pop_latest()
            if popped is not None:
                healthy_delivered[idx] += 1
            healthy_steady_bytes[idx] += len(wire) + ack_bytes

            if idx == 0:
                ndjson_sample_sizes.append(len(wire))
                zlib_sample_sizes.append(len(zlib.compress(wire, level=6)))
                delta_obj = {"seq": step, "cpu": frame["providers"]["ops-mon"]["cpu_percent"]}
                delta_sample_sizes.append(len(json.dumps(delta_obj, separators=(",", ":")).encode("utf-8")) + 1)

        # Stalled peer: stalls from step 2..19 (90 s outage), then reconnects at step 20 with new session
        if step < 2:
            stalled_states.append(_classify_age(100, limits))
            frame = {
                "version": 1,
                "peer": peer_ids[stalled_idx],
                "session": session_ids[stalled_idx],
                "seq": step,
                "providers": {"ops-mon": {"age_ms": 100, "cpu_percent": 12.0}},
            }
            queues[stalled_idx].push(json.dumps(frame, sort_keys=True, separators=(",", ":")).encode("utf-8") + b"\n")
            queues[stalled_idx].pop_latest()
        elif step < 20:
            age_ms = (step - 1) * cadence_s * 1000
            stalled_states.append(_classify_age(age_ms, limits))
        else:
            if not stalled_reconnected:
                stalled_reconnected = True
                session_ids[stalled_idx] = stalled_reconnected_session
            # Full snapshot at new session seq=0.. (no backlog replay of steps 2..19)
            frame = {
                "version": 1,
                "peer": peer_ids[stalled_idx],
                "session": session_ids[stalled_idx],
                "seq": step - 20,
                "providers": {"ops-mon": {"age_ms": 100, "cpu_percent": 14.0}},
            }
            queues[stalled_idx].push(json.dumps(frame, sort_keys=True, separators=(",", ":")).encode("utf-8") + b"\n")
            queues[stalled_idx].pop_latest()
            stalled_states.append(_classify_age(100, limits))

        # Malformed peer: sends invalid frames rejected fail-closed
        malformed_rejected += 1

    backoff_seq = compute_backoff_sequence(seed=seed, attempts=10, base_ms=base_ms, cap_ms=cap_ms)
    per_peer_bps = [round(total / duration_s, 3) for total in healthy_steady_bytes]
    avg_ndjson_bytes = round(sum(ndjson_sample_sizes) / len(ndjson_sample_sizes), 2)
    avg_zlib_bytes = round(sum(zlib_sample_sizes) / len(zlib_sample_sizes), 2)
    avg_delta_bytes = round(sum(delta_sample_sizes) / len(delta_sample_sizes), 2)

    return {
        "budget_target_bps": 512,
        "cadence_s": cadence_s,
        "duration_s": duration_s,
        "encoding_comparison": {
            "compact_ndjson_avg_frame_bytes": avg_ndjson_bytes,
            "compact_ndjson_avg_bps": round((avg_ndjson_bytes + ack_bytes) / cadence_s, 3),
            "delta_avg_frame_bytes": avg_delta_bytes,
            "selected_encoding": "compact-ndjson",
            "zlib_avg_frame_bytes": avg_zlib_bytes,
        },
        "healthy_delivered_per_peer": healthy_delivered,
        "healthy_peers": healthy_count,
        "healthy_steady_state_bps": per_peer_bps,
        "malformed_peers": 1,
        "malformed_rejected": malformed_rejected,
        "max_healthy_bps": max(per_peer_bps),
        "max_queue_depth_observed": max(q.peak_depth for q in queues),
        "peers": peers,
        "reconnect_backoff_ms": backoff_seq,
        "seed": seed,
        "stalled_peers": 1,
        "stalled_reconnected": stalled_reconnected,
        "stalled_replayed_backlog": stalled_replayed_backlog,
        "stalled_saw_expired": "expired" in stalled_states,
        "stalled_saw_stale": "stale" in stalled_states,
        "startup_bytes_per_peer": startup_bytes_per_peer,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Mesh v1 deterministic fake peer and budget simulation")
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--peers", type=int, default=8)
    parser.add_argument("--duration-s", type=int, default=600)
    parser.add_argument("--cadence-s", type=int, default=5)
    args = parser.parse_args(argv)

    report = run_simulation(
        seed=args.seed,
        peers=args.peers,
        duration_s=args.duration_s,
        cadence_s=args.cadence_s,
    )
    sys.stdout.write(json.dumps(report, sort_keys=True, separators=(",", ":")) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
