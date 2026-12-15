#!/usr/bin/env python3
"""Measure deterministic Mesh v1 application bytes, without opening sockets."""

from __future__ import annotations

import argparse
import json
import random
import struct
import sys
import uuid
import zlib
from pathlib import Path
from typing import Any

from decode import DecodeError, decode_summary_frame

PROTOCOL_DIR = Path(__file__).resolve().parent
LIMITS_PATH = PROTOCOL_DIR / "schema" / "limits.json"
WIRE_CATEGORIES = ("telemetry", "discovery", "keepalives", "reconnect_retries")


def load_limits() -> dict[str, Any]:
    return json.loads(LIMITS_PATH.read_text(encoding="utf-8"))


def compute_backoff_sequence(
    seed: int,
    attempts: int,
    base_ms: int = 1000,
    cap_ms: int = 60000,
) -> list[int]:
    """Compute deterministic reconnect delays with inclusive [ceiling//2, ceiling] jitter."""
    rng = random.Random(seed)
    ceiling = min(base_ms, cap_ms)
    delays = []
    for _ in range(attempts):
        delays.append(rng.randint(ceiling // 2, ceiling))
        ceiling = min(cap_ms, ceiling * 2)
    return delays


class LatestOnlyQueue:
    """Keep the newest queued frame for a peer and discard superseded frames."""

    def __init__(self) -> None:
        self._frame: bytes | None = None
        self.peak_depth = 0
        self.dropped_superseded = 0

    def push(self, frame_bytes: bytes) -> None:
        if self._frame is not None:
            self.dropped_superseded += 1
        self._frame = frame_bytes
        self.peak_depth = 1

    def pop_latest(self) -> bytes | None:
        frame, self._frame = self._frame, None
        return frame


def _wire(message: dict[str, Any]) -> bytes:
    return json.dumps(message, sort_keys=True, separators=(",", ":")).encode("utf-8") + b"\n"


def _deterministic_uuid(rng: random.Random) -> str:
    return str(uuid.UUID(int=rng.getrandbits(128), version=4))


def _classify_age(age_ms: int, limits: dict[str, Any]) -> str:
    if age_ms <= limits["stale_after_ms"]:
        return "fresh"
    if age_ms <= limits["expiry_after_ms"]:
        return "stale"
    return "expired"


def _delta(previous: dict[str, Any], current: dict[str, Any]) -> dict[str, Any]:
    """Produce a lossless merge patch for the closed Mesh v1 object vocabulary."""
    changes: dict[str, Any] = {key: None for key in previous.keys() - current.keys()}
    for key, value in current.items():
        old = previous.get(key)
        if isinstance(value, dict) and isinstance(old, dict):
            nested = _delta(old, value)
            if nested:
                changes[key] = nested
        elif old != value:
            changes[key] = value
    return changes


def _merge_patch(previous: dict[str, Any], patch: dict[str, Any]) -> dict[str, Any]:
    result = previous.copy()
    for key, value in patch.items():
        if value is None:
            result.pop(key, None)
        elif isinstance(value, dict):
            result[key] = _merge_patch(previous.get(key, {}), value)
        else:
            result[key] = value
    return result


class WireLedger:
    def __init__(self) -> None:
        self.bytes = {
            category: {"to_peer": 0, "from_peer": 0} for category in WIRE_CATEGORIES
        }
        self.messages = {
            category: {"to_peer": 0, "from_peer": 0} for category in WIRE_CATEGORIES
        }

    def record(self, category: str, *, to_peer: bytes = b"", from_peer: bytes = b"") -> None:
        for direction, payload in (("to_peer", to_peer), ("from_peer", from_peer)):
            if payload:
                self.bytes[category][direction] += len(payload)
                self.messages[category][direction] += 1

    def total(self) -> int:
        return sum(sum(directions.values()) for directions in self.bytes.values())


def _sub_request(client: str) -> bytes:
    return _wire({
        "version": 1,
        "op": "subscribe",
        "client": client,
        "capabilities": ["ops-mon.sample", "resource-cop.pressure", "sleepi.aggregate"],
    })


def _sub_result(client: str) -> bytes:
    return _wire({
        "version": 1,
        "op": "subscribed",
        "client": client,
        "results": {
            "ops-mon.sample": "supported",
            "resource-cop.pressure": "supported",
            "sleepi.aggregate": "supported",
        },
    })


def _summary(peer: str, session: str, step: int, idx: int) -> dict[str, Any]:
    return {
        "version": 1,
        "peer": peer,
        "session": session,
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


def run_simulation(
    seed: int = 42,
    peers: int = 8,
    duration_s: int = 600,
    cadence_s: int = 5,
    *,
    extra_overhead_bytes: int = 0,
) -> dict[str, Any]:
    """Measure serialized application messages over a fixed virtual-time workload."""
    if peers < 3 or cadence_s < 1 or duration_s < cadence_s:
        raise ValueError("Require at least 3 peers and one complete positive sampling interval")
    if extra_overhead_bytes < 0:
        raise ValueError("Extra overhead must be nonnegative")
    limits = load_limits()
    intervals = duration_s // cadence_s
    rng = random.Random(seed)
    client = _deterministic_uuid(rng)
    request, response = _sub_request(client), _sub_result(client)
    peer_ids = [_deterministic_uuid(rng) for _ in range(peers)]
    sessions = [_deterministic_uuid(rng) for _ in range(peers)]
    ledgers = [WireLedger() for _ in range(peers)]
    queues = [LatestOnlyQueue() for _ in range(peers)]
    stalled_idx, malformed_idx = peers - 2, peers - 1
    healthy_delivered = [0] * stalled_idx
    unexpected_deliveries = [0] * peers
    stalled_states: list[str] = []
    stalled_replayed = 0
    original_session = sessions[stalled_idx]
    malformed_rejected = 0
    retry_delays = []
    retry_times = []
    recovered_ms = None
    recovered_frame = None

    # Model a 90 s outage after the first two observations. Attempts start after
    # the seeded delay and only the first attempt after link restoration succeeds.
    stall_ms = 2 * cadence_s * 1000
    restore_ms = stall_ms + 90_000
    next_retry_ms = stall_ms
    backoff = iter(compute_backoff_sequence(
        seed, 20, limits["reconnect_base_ms"], limits["reconnect_cap_ms"]
    ))
    next_delay = next(backoff)
    next_retry_ms += next_delay

    comparison_totals = {
        "compact_ndjson": [0] * stalled_idx,
        "zlib": [0] * stalled_idx,
        "delta": [0] * stalled_idx,
    }
    previous: list[dict[str, Any]] = [{} for _ in range(stalled_idx)]
    for step in range(intervals):
        now_ms = step * cadence_s * 1000
        while recovered_ms is None and next_retry_ms <= now_ms:
            retry_delays.append(next_delay)
            retry_times.append(next_retry_ms)
            success = next_retry_ms >= restore_ms
            ledgers[stalled_idx].record(
                "reconnect_retries", to_peer=request, from_peer=response if success else b""
            )
            if success:
                recovered_ms = next_retry_ms
                sessions[stalled_idx] = _deterministic_uuid(rng)
                # A frame queued while disconnected belongs to the old session.
                queues[stalled_idx].pop_latest()
            else:
                next_delay = next(backoff)
                next_retry_ms += next_delay

        for idx, ledger in enumerate(ledgers):
            connected = idx != stalled_idx or now_ms < stall_ms or recovered_ms is not None
            if now_ms % 30_000 < cadence_s * 1000:
                ledger.record(
                    "discovery",
                    to_peer=_wire({"op": "probe", "peer": peer_ids[idx], "version": 1}),
                    from_peer=_wire({"op": "announce", "peer": peer_ids[idx], "version": 1})
                    if connected else b"",
                )
            if connected:
                ledger.record(
                    "keepalives",
                    to_peer=_wire({"ping": step, "pad": "x" * extra_overhead_bytes})
                    if extra_overhead_bytes else _wire({"ping": step}),
                    from_peer=_wire({"pong": step}),
                )

            if idx == malformed_idx:
                invalid = _wire({"version": 1, "providers": []})
                ledger.record("telemetry", from_peer=invalid)
                try:
                    decode_summary_frame(invalid)
                except DecodeError:
                    malformed_rejected += 1
                continue

            seq = step
            if idx == stalled_idx and recovered_ms is not None:
                first_sample = (recovered_ms + cadence_s * 1000 - 1) // (cadence_s * 1000)
                seq -= first_sample
            frame = _summary(peer_ids[idx], sessions[idx], seq, idx)
            raw = _wire(frame)
            queue = queues[idx]
            queue.push(raw)
            if not connected:
                elapsed = now_ms - (stall_ms - cadence_s * 1000)
                stalled_states.append(_classify_age(elapsed, limits))
                continue

            delivered = queue.pop_latest()
            if delivered is None:
                continue
            ledger.record("telemetry", from_peer=delivered)
            _, metadata = decode_summary_frame(delivered)
            # A delivered frame must match the latest scheduled sample. Counting
            # every valid frame would let a repeat stand in for a missing sample.
            identity = (metadata["peer"], metadata["session"], metadata["seq"])
            if identity != (peer_ids[idx], sessions[idx], seq):
                unexpected_deliveries[idx] += 1
                if idx == stalled_idx and metadata["peer"] == peer_ids[idx]:
                    is_prior_session = recovered_ms is not None and metadata["session"] == original_session
                    is_prior_sample = metadata["session"] == sessions[idx] and metadata["seq"] < seq
                    stalled_replayed += is_prior_session or is_prior_sample
                continue
            if idx == stalled_idx:
                stalled_states.append(metadata["freshness"]["ops-mon"])
                if recovered_ms is not None and seq == 0:
                    recovered_frame = json.loads(delivered)
                continue

            healthy_delivered[idx] += 1
            frame = json.loads(delivered)
            compressed = zlib.compress(delivered, level=6)
            # A four-byte encoded length prefixes each separately compressed frame.
            packet = struct.pack(">I", len(compressed)) + compressed
            bounded = zlib.decompressobj()
            expanded = bounded.decompress(packet[4:], limits["max_decoded_bytes"] + 1)
            if expanded != delivered or not bounded.eof or len(expanded) > limits["max_decoded_bytes"]:
                raise ValueError("Compression comparison exceeded its decoded-size ceiling")
            patch = _delta(previous[idx], frame)
            if _merge_patch(previous[idx], patch) != frame:
                raise ValueError("Delta comparison lost a field")
            delta_wire = _wire(patch)
            previous[idx] = frame
            for encoding, size in (
                ("compact_ndjson", len(delivered)), ("zlib", len(packet)), ("delta", len(delta_wire))
            ):
                comparison_totals[encoding][idx] += size

    healthy_bps = [ledger.total() / duration_s for ledger in ledgers[:stalled_idx]]
    comparison = {"selected_encoding": "compact-ndjson"}
    count = sum(healthy_delivered)
    for encoding, sizes in comparison_totals.items():
        rates = [
            (ledger.total() - ledger.bytes["telemetry"]["from_peer"] + size) / duration_s
            for ledger, size in zip(ledgers[:stalled_idx], sizes)
        ]
        comparison[f"{encoding}_avg_frame_bytes"] = round(sum(sizes) / count, 2) if count else 0
        comparison[f"{encoding}_avg_bps"] = round(sum(rates) / len(rates), 3)
        comparison[f"{encoding}_max_bps"] = round(max(rates), 3)

    return {
        "budget_target_bps": 512,
        "cadence_s": cadence_s,
        "duration_s": duration_s,
        "encoding_comparison": comparison,
        "healthy_delivered_per_peer": healthy_delivered,
        "healthy_peers": stalled_idx,
        "healthy_steady_state_bps": [round(rate, 3) for rate in healthy_bps],
        "malformed_peers": 1,
        "malformed_rejected": malformed_rejected,
        "max_healthy_bps": max(healthy_bps),
        "max_queue_depth_observed": max(queue.peak_depth for queue in queues),
        "peers": peers,
        "reconnect_backoff_ms": retry_delays,
        "reconnect_attempts_ms": retry_times,
        "seed": seed,
        "stalled_peers": 1,
        "stalled_reconnected": recovered_frame is not None,
        "stalled_replayed_backlog": stalled_replayed,
        "stalled_saw_expired": "expired" in stalled_states,
        "stalled_saw_stale": "stale" in stalled_states,
        "stalled_freshness_transitions": [
            state for i, state in enumerate(stalled_states) if not i or stalled_states[i - 1] != state
        ],
        "stalled_original_session": original_session,
        "stalled_recovered_frame": recovered_frame,
        "startup_bytes_per_peer": len(request) + len(response),
        "startup_bytes_by_direction_per_peer": {"to_peer": len(request), "from_peer": len(response)},
        "unexpected_deliveries_per_peer": unexpected_deliveries,
        "steady_wire_bytes_per_peer": [ledger.bytes for ledger in ledgers],
        "steady_wire_messages_per_peer": [ledger.messages for ledger in ledgers],
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Mesh v1 deterministic application-byte simulation")
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--peers", type=int, default=8)
    parser.add_argument("--duration-s", type=int, default=600)
    parser.add_argument("--cadence-s", type=int, default=5)
    args = parser.parse_args(argv)

    try:
        report = run_simulation(
            seed=args.seed, peers=args.peers, duration_s=args.duration_s, cadence_s=args.cadence_s
        )
    except ValueError as exc:
        parser.error(str(exc))
    sys.stdout.write(json.dumps(report, sort_keys=True, separators=(",", ":")) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
