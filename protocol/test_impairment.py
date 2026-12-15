#!/usr/bin/env python3
"""Exercise the public P08 trace gate against real simulated and seeded bad runs."""

import copy
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import impairment

CLI = Path(__file__).with_name("impairment.py")


def cli(*args):
    return subprocess.run([sys.executable, "-B", str(CLI), *args], capture_output=True)


class ImpairmentTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.profiles = impairment.load_profiles(impairment.PROFILES)
        cls.runs = {}
        for name in ("clean", "constrained", "disabled"):
            run = cli("run", name, "--seed", "42")
            run.check_returncode()
            cls.runs[name] = run.stdout

    def check_trace(self, trace, error=None):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "trace.json"
            path.write_bytes(impairment.encoded(trace))
            run = cli("check", str(path))
        self.assertEqual(run.returncode, 0 if error is None else 2, run.stderr.decode())
        self.assertEqual(run.stdout, b"")
        if error is not None:
            self.assertIn(error, run.stderr.decode())

    def test_profiles_reproduce_and_report_observed_events(self):
        actual = self.runs["constrained"]
        self.assertEqual(actual, cli("run", "constrained", "--seed", "42").stdout)
        self.assertNotEqual(actual, cli("run", "constrained", "--seed", "43").stdout)
        report = json.loads(actual)
        self.check_trace(report)
        self.assertEqual(report["outage_events"], [
            ["link-down", "impaired", 60_000],
            ["link-up", "impaired", 150_000],
        ])
        packets = report["metrics"]["packet_counts"]
        for path in impairment.PATHS:
            for direction in impairment.DIRECTIONS:
                self.assertGreater(packets[path][direction]["loss"], 0)
        for direction in impairment.DIRECTIONS:
            counts = packets["healthy"][direction]
            selected, remaining = divmod(sum(counts.values()), 50)
            self.assertLessEqual(selected, counts["loss"])
            self.assertLessEqual(counts["loss"], selected + bool(remaining))

    def test_constrained_recovers_while_healthy_peer_advances(self):
        clean = json.loads(self.runs["clean"])
        report = json.loads(self.runs["constrained"])
        self.check_trace(clean)
        self.assertEqual(clean["input_sha256"], report["input_sha256"])
        self.assertEqual(clean["cadence_ms"], report["cadence_ms"])
        self.assertEqual(clean["duration_ms"], report["duration_ms"])
        self.assertEqual(clean["seed"], report["seed"])
        self.assertEqual(clean["metrics"]["peers"]["impaired"]["missed_samples"], 0)
        metrics = report["metrics"]
        impaired = metrics["peers"]["impaired"]
        self.assertEqual(impaired["recovery_ms"], 30_310)
        self.assertEqual(impaired["freshness"], [
            [10_000, "fresh"], [70_000, "stale"], [115_000, "expired"], [185_000, "fresh"],
        ])
        self.assertEqual(impaired["missed_samples"], 28)
        self.assertEqual(metrics["peers"]["healthy"]["missed_samples"], 7)
        self.assertEqual(set(impaired["viewers"]), {"ops-mon", "ops-man"})
        self.assertEqual(impaired["viewers"]["ops-mon"], impaired["viewers"]["ops-man"])
        self.assertEqual(set(impaired["viewers"]["ops-man"]["values"]), {"ops-mon", "resource-cop", "sleepi"})
        self.assertGreater(metrics["steady_bytes"]["impaired"]["reconnect"]["request"], 0)
        self.assertIsNone(metrics["process_cpu_ms"])
        self.assertIsNone(metrics["process_rss_bytes"])

    def test_bad_parameters_and_missing_impairment_fail_same_gate(self):
        with tempfile.TemporaryDirectory() as temporary:
            file = Path(temporary) / "profiles.json"
            for change in ({"rtt_ms": 500}, {"rate_kbit_s": 128}, {"loss_percent": 101}, {"outage": None},
                           {"unknown": 2}):
                with self.subTest(change=change):
                    profiles = copy.deepcopy(self.profiles)
                    profiles["constrained"].update(change)
                    file.write_bytes(impairment.encoded({"version": 1, "profiles": profiles}))
                    run = cli("--profiles", str(file), "run", "constrained")
                    self.assertEqual(run.returncode, 2)
                    self.assertEqual(run.stdout, b"")
        for mutation, error in (
            (lambda report: report["outage_events"].pop(), "outage schedule mismatch"),
            (lambda report: report["outage_events"][1].__setitem__(2, 250_000), "outage schedule mismatch"),
            (lambda report: report["trace"][0]["packets"][0].__setitem__(2, 1), "rate serialization mismatch"),
            (lambda report: report["trace"][0]["packets"][0].__setitem__(3, 9), "RTT propagation mismatch"),
            (lambda report: next(packet for row in report["trace"] for packet in row["packets"]
                                 if packet[4] == "loss").__setitem__(4, "arrived"), "loss or outage event mismatch"),
        ):
            with self.subTest(error=error):
                trace = json.loads(self.runs["constrained"])
                mutation(trace)
                self.check_trace(trace, error)

    def test_controls_fail_unchanged_delivery_and_accounting_gates(self):
        report = json.loads(self.runs["constrained"])
        healthy = report["peers"]["healthy"]["deliveries"]
        healthy[12]["frame"] = healthy[11]["frame"]
        self.check_trace(report, "healthy stale or duplicate delivery")
        report = json.loads(self.runs["constrained"])
        report["metrics"]["steady_bytes"]["impaired"]["reconnect"]["request"] += 1
        self.check_trace(report, "traffic or observation accounting mismatch")
        report = json.loads(self.runs["constrained"])
        report["trace"][0]["stage"] = "hidden"
        self.check_trace(report, "unexpected transport event")

    def test_runtime_mutations_catch_propagated_stall_and_excess_recovery(self):
        sample = impairment.Peer.sample

        def run_with_fault(path, begin, end):
            def broken_sample(peer):
                if peer.name != path or not begin <= peer.clock.now < end:
                    sample(peer)
                elif peer.connected:
                    peer.sequence += 1

            with patch.object(impairment.Peer, "sample", broken_sample):
                return impairment.build_report(self.profiles, "constrained", 42)

        self.check_trace(run_with_fault("healthy", 60_000, 150_000), "healthy peer stopped during outage")
        self.check_trace(run_with_fault("impaired", 150_000, 230_000), "recovery exceeded reconnect cap plus two samples")

    def test_disabled_emitter_or_surviving_worker_fails_same_gate(self):
        disabled = json.loads(self.runs["disabled"])
        self.check_trace(disabled)
        self.assertEqual(disabled["trace"], [])
        self.assertEqual(disabled["pending_workers"], 0)
        self.assertEqual(disabled["peers"], {})
        disabled["trace"].append(json.loads(self.runs["clean"])["trace"][0])
        self.check_trace(disabled, "disabled transport emitted events")
        disabled = json.loads(self.runs["disabled"])
        disabled["pending_workers"] = 1
        self.check_trace(disabled, "scheduled workers remain")


if __name__ == "__main__":
    unittest.main()
