#!/usr/bin/env python3
"""Tests for Mesh v1 deterministic fake peer and 8-peer budget simulation."""

from __future__ import annotations

import json
import subprocess
import sys
import unittest
import uuid
from pathlib import Path
from unittest.mock import patch

import fake_peer

PROTOCOL_DIR = Path(__file__).resolve().parent
FAKE_PEER = PROTOCOL_DIR / "fake_peer.py"


class FakePeerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.command = [
            sys.executable, "-B", str(FAKE_PEER), "--seed", "42", "--peers", "8",
            "--duration-s", "600", "--cadence-s", "5",
        ]
        cls.run_output = subprocess.check_output(cls.command)
        cls.report = json.loads(cls.run_output)

    def check_budget_and_isolation(self, report: dict) -> None:
        self.assertEqual(report["peers"], 8)
        self.assertEqual(report["healthy_peers"], 6)
        self.assertEqual(report["stalled_peers"], 1)
        self.assertEqual(report["malformed_peers"], 1)
        self.assertEqual(report["stalled_replayed_backlog"], 0, "old-session backlog replayed")
        self.assertEqual(report["unexpected_deliveries_per_peer"], [0] * 8, "unexpected sample delivered")
        self.assertEqual(report["healthy_delivered_per_peer"], [120] * 6, "latest sample omitted")
        self.assertEqual(
            report["stalled_freshness_transitions"], ["fresh", "stale", "expired", "fresh"]
        )
        restarted = report["stalled_recovered_frame"]
        self.assertTrue(report["stalled_reconnected"])
        self.assertEqual(str(uuid.UUID(restarted["session"])), restarted["session"])
        self.assertNotEqual(restarted["session"], report["stalled_original_session"])
        self.assertEqual(restarted["seq"], 0)
        self.assertEqual(set(restarted["providers"]), {"ops-mon", "resource-cop", "sleepi"})
        self.assertEqual(report["malformed_rejected"], 120)
        self.assertEqual(report["max_queue_depth_observed"], 1)
        self.assertLessEqual(report["max_healthy_bps"], 512, "healthy peer exceeded wire budget")

    def check_wire_accounting(self, report: dict) -> None:
        expected_messages = [
            {
                "telemetry": {"to_peer": 0, "from_peer": 120},
                "discovery": {"to_peer": 20, "from_peer": 20},
                "keepalives": {"to_peer": 120, "from_peer": 120},
                "reconnect_retries": {"to_peer": 0, "from_peer": 0},
            }
        ] * 6
        self.assertEqual(report["steady_wire_messages_per_peer"][:6], expected_messages)
        self.assertEqual(report["startup_bytes_by_direction_per_peer"], {"to_peer": 156, "from_peer": 188})
        self.assertEqual(report["startup_bytes_per_peer"], 344)
        ledgers = report["steady_wire_bytes_per_peer"]
        times = report["reconnect_attempts_ms"]
        delays = report["reconnect_backoff_ms"]
        self.assertEqual(len(times), len(delays))
        self.assertGreater(len(times), 1)
        self.assertTrue(all(t < 100_000 for t in times[:-1]))
        self.assertGreaterEqual(times[-1], 100_000)
        for idx, (elapsed, delay) in enumerate(zip(times, delays)):
            ceiling = min(60000, 1000 * (2**idx))
            self.assertLessEqual(delay, ceiling)
            self.assertGreaterEqual(delay, ceiling // 2)
            self.assertEqual(elapsed, 10_000 + sum(delays[:idx + 1]))

        # Count control message bytes independently of the simulator's ledger.
        self.assertEqual(ledgers[6]["reconnect_retries"], {
            "to_peer": 156 * len(times), "from_peer": 188,
        })
        for ledger in ledgers[:6]:
            self.assertEqual(ledger["discovery"], {"to_peer": 1460, "from_peer": 1520})
            self.assertEqual(ledger["keepalives"], {"to_peer": 1450, "from_peer": 1450})
        expected_rates = [
            sum(sum(category.values()) for category in ledger.values()) / 600
            for ledger in ledgers[:6]
        ]
        self.assertEqual(report["healthy_steady_state_bps"], [round(r, 3) for r in expected_rates])
        self.assertEqual(report["max_healthy_bps"], max(expected_rates))

    def test_8_peer_10min_simulation_meets_budget_and_isolation(self) -> None:
        self.check_budget_and_isolation(self.report)
        self.check_wire_accounting(self.report)

    def test_deterministic_seed_produces_byte_identical_reports(self) -> None:
        self.assertEqual(self.run_output, subprocess.check_output(self.command))

    def test_latest_only_queue_drops_superseded_frames(self) -> None:
        queue = fake_peer.LatestOnlyQueue()
        queue.push(b"frame-1")
        queue.push(b"frame-2")
        queue.push(b"frame-3")
        self.assertEqual(queue.peak_depth, 1)
        self.assertEqual(queue.dropped_superseded, 2)
        self.assertEqual(queue.pop_latest(), b"frame-3")
        self.assertIsNone(queue.pop_latest())

    def test_known_bad_overhead_exceeds_same_budget_gate(self) -> None:
        over = fake_peer.run_simulation(extra_overhead_bytes=2500)
        with self.assertRaisesRegex(AssertionError, "exceeded wire budget"):
            self.check_budget_and_isolation(over)

    def test_known_bad_omissions_fail_same_accounting_gate(self) -> None:
        record = fake_peer.WireLedger.record
        for omitted in ("discovery", "keepalives", "reconnect_retries"):
            with self.subTest(category=omitted):
                def omit(ledger, category, **messages):
                    if category != omitted:
                        record(ledger, category, **messages)

                with patch.object(fake_peer.WireLedger, "record", omit):
                    report = fake_peer.run_simulation()
                with self.assertRaises(AssertionError):
                    self.check_wire_accounting(report)

    def test_known_bad_backlog_fails_same_recovery_gate(self) -> None:
        pop_latest = fake_peer.LatestOnlyQueue.pop_latest
        original = self.report["stalled_original_session"]
        restarted = self.report["stalled_recovered_frame"]["session"]
        old_frame = None

        def replay(queue):
            nonlocal old_frame
            raw = pop_latest(queue)
            if raw:
                frame = json.loads(raw)
                if frame["session"] == original and frame["seq"] >= 2:
                    old_frame = raw
                if frame["session"] == restarted and frame["seq"] == 0:
                    return old_frame
            return raw

        with patch.object(fake_peer.LatestOnlyQueue, "pop_latest", replay):
            report = fake_peer.run_simulation()
        self.assertEqual(report["stalled_replayed_backlog"], 1)
        with self.assertRaisesRegex(AssertionError, "old-session backlog replayed"):
            self.check_budget_and_isolation(report)

    def test_known_bad_active_session_replay_and_omission_fail_latest_only_gate(self) -> None:
        pop_latest = fake_peer.LatestOnlyQueue.pop_latest
        for replacement, diagnostic in (("replay", "unexpected sample"), ("omit", "latest sample omitted")):
            with self.subTest(replacement=replacement):
                first_queue = None
                previous = None

                def replace_delivery(queue):
                    nonlocal first_queue, previous
                    raw = pop_latest(queue)
                    if first_queue is None:
                        first_queue = queue
                    if raw is None or queue is not first_queue:
                        return raw
                    prior, previous = previous, raw
                    if json.loads(raw)["seq"] == 20:
                        return prior if replacement == "replay" else None
                    return raw

                with patch.object(fake_peer.LatestOnlyQueue, "pop_latest", replace_delivery):
                    report = fake_peer.run_simulation()
                self.assertEqual(report["healthy_delivered_per_peer"], [119, 120, 120, 120, 120, 120])
                expected_unexpected = [int(replacement == "replay")] + [0] * 7
                self.assertEqual(report["unexpected_deliveries_per_peer"], expected_unexpected)
                with self.assertRaisesRegex(AssertionError, diagnostic):
                    self.check_budget_and_isolation(report)

    def test_known_bad_malformed_acceptance_fails_same_isolation_gate(self) -> None:
        decode = fake_peer.decode_summary_frame

        def accept_malformed(raw):
            if isinstance(json.loads(raw)["providers"], list):
                return {}, {}
            return decode(raw)

        with patch.object(fake_peer, "decode_summary_frame", accept_malformed):
            report = fake_peer.run_simulation()
        self.assertEqual(report["malformed_rejected"], 0)
        with self.assertRaisesRegex(AssertionError, "0 != 120"):
            self.check_budget_and_isolation(report)


if __name__ == "__main__":
    unittest.main()
