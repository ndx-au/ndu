#!/usr/bin/env python3
"""Tests for Mesh v1 deterministic fake peer and 8-peer budget simulation."""

from __future__ import annotations

import json
import subprocess
import sys
import unittest
from pathlib import Path

PROTOCOL_DIR = Path(__file__).resolve().parent
FAKE_PEER = PROTOCOL_DIR / "fake_peer.py"
sys.path.insert(0, str(PROTOCOL_DIR))
import fake_peer  # noqa: E402


class FakePeerTests(unittest.TestCase):
    def test_8_peer_10min_simulation_meets_budget_and_isolation(self) -> None:
        report = fake_peer.run_simulation(seed=42, peers=8, duration_s=600, cadence_s=5)
        self.assertEqual(report["peers"], 8)
        self.assertEqual(report["healthy_peers"], 6)
        self.assertEqual(report["stalled_peers"], 1)
        self.assertEqual(report["malformed_peers"], 1)
        self.assertEqual(report["healthy_delivered_per_peer"], [120] * 6)
        self.assertTrue(report["stalled_saw_stale"])
        self.assertTrue(report["stalled_saw_expired"])
        self.assertTrue(report["stalled_reconnected"])
        self.assertEqual(report["stalled_replayed_backlog"], 0)
        self.assertEqual(report["malformed_rejected"], 120)
        self.assertLessEqual(report["max_queue_depth_observed"], 1)
        self.assertLessEqual(report["max_healthy_bps"], 512)
        for delay in report["reconnect_backoff_ms"]:
            self.assertLessEqual(delay, 60000)

    def test_deterministic_seed_produces_byte_identical_reports(self) -> None:
        cmd = [sys.executable, "-B", str(FAKE_PEER), "--seed", "42", "--peers", "8", "--duration-s", "600", "--cadence-s", "5"]
        p1 = subprocess.run(cmd, capture_output=True, check=True)
        p2 = subprocess.run(cmd, capture_output=True, check=True)
        self.assertEqual(p1.stdout, p2.stdout)
        parsed = json.loads(p1.stdout.decode("utf-8"))
        self.assertLessEqual(parsed["max_healthy_bps"], 512)

    def test_latest_only_queue_drops_superseded_frames(self) -> None:
        q = fake_peer.LatestOnlyQueue(max_depth=1)
        q.push(b"frame-1")
        q.push(b"frame-2")
        q.push(b"frame-3")
        self.assertEqual(q.peak_depth, 1)
        self.assertEqual(q.dropped_superseded, 2)
        self.assertEqual(q.pop_latest(), b"frame-3")
        self.assertIsNone(q.pop_latest())


if __name__ == "__main__":
    unittest.main()
