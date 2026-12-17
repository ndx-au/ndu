"""Synthetic control data for the offline reviewer, never physical evidence."""
import copy
import hashlib
import subprocess
import sys
import json
from pathlib import Path
import tempfile
import unittest

import qualify_alpha7 as q


def control():
    doc = q.template()
    doc["source"] = "physical"  # Exercise validation of the declared physical format only.
    doc["limits"] = {"age_ms": 5000, "cpu_points": 1, "memory_bytes": 1024}
    assets = {f"{name}-{target}": "a" * 64 for target in q.HOSTS for name in q.NAMES}
    for label, target in zip("ABCD", q.HOSTS):
        person = dict.fromkeys(doc["participants"][label], True)
        person.update(target=target, digests={k: "a" * 64 for k in q.NAMES})
        doc["participants"][label] = person
    for transport in q.TRANSPORTS:
        cycles = []
        for index in range(1, 11):
            start = index * 10000 + (1000000 if transport == "tailnet" else 0)
            paths = {}
            for pair in q.PAIRS:
                samples = [dict(age_ms=10, sequence=i, cpu=i, reference_cpu=i,
                                memory_bytes=12000+i, reference_memory_bytes=12000+i)
                           for i in range(2)]
                paths[pair] = dict(transport=transport, observed_at_ms=start,
                                   discovery_ms=0, connected_ms=12, first_ms=24,
                                   payload_bytes=50, interface_bytes=120, samples=samples)
            cycles.append(dict(cycle=index, start_ms=start, end_ms=start+9000, controls=dict.fromkeys(q.CONTROLS, True), paths=paths))
        doc["runs"][transport] = cycles
    return doc, assets


class Gate(unittest.TestCase):
    def setUp(self):
        self.doc, self.assets = control()
        self.limits = self.doc["limits"].copy()

    def test_candidate_cli(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            pin, marker, evidence, limits = [root / k for k in ("pin", "marker", "data", "limits")]
            revision = "b" * 40
            targets = [q.HOSTS[0], q.HOSTS[-1]]
            raw = {"revision": revision, "assets": {
                f"{name}-{host}": "a" * 64 for name in q.NAMES for host in targets}}

            def write_pin():
                marker.write_text(json.dumps(raw))
                pin.write_text(json.dumps(dict(schema="ndu-trial-v1", revision=revision,
                    targets=targets, marker_sha256=hashlib.sha256(marker.read_bytes()).hexdigest())))

            def run(code, *args):
                result = subprocess.run([sys.executable, "-B", q.__file__, *args],
                                        capture_output=True, timeout=10)
                self.assertEqual(result.returncode, code, result.stderr)
                if code != 2:
                    return json.loads(result.stdout)

            write_pin()
            self.assertEqual(run(0, "--template")["revision"], q.REVISION)
            self.assertEqual(run(0, "--candidate", pin, "--template")["revision"], revision)
            limits.write_text(json.dumps(self.limits))
            args = ["--marker", marker, "--evidence", evidence, "--approved-limits", limits]
            candidate = ["--candidate", pin, *args]
            self.doc["revision"] = revision
            evidence.write_text(json.dumps(self.doc))
            run(2, *args)
            self.assertIn("B.binary_mismatch", run(1, *candidate)["gaps"])
            for person in self.doc["participants"].values():
                person["target"] = targets[0]
            evidence.write_text(json.dumps(self.doc))
            self.assertEqual(run(0, *candidate)["status"], "ready_for_review")
            self.doc["revision"] = q.REVISION
            evidence.write_text(json.dumps(self.doc))
            run(1, *candidate)
            marker.write_bytes(marker.read_bytes() + b" ")
            run(2, *candidate)
            raw["revision"] = "c" * 40
            write_pin()
            run(2, *candidate)
            raw["revision"] = revision
            raw["assets"].popitem()
            write_pin()
            run(2, *candidate)
            pin.write_text('{"revision":1,"revision":2}')
            run(2, "--candidate", pin, "--template")

    def test_complete_matrix(self):
        report = q.review(self.doc, self.assets, self.limits)
        self.assertEqual(report["status"], "ready_for_review")
        self.assertEqual(len(q.PAIRS), 12)
        self.assertEqual(report["transports"]["lan"]["streak"], 10)
        self.assertEqual(report["transports"]["tailnet"]["streak"], 10)

    def test_failed_cycle_requires_ten_more(self):
        cycles = self.doc["runs"]["lan"]
        cycles[0]["paths"]["A>B"] = {"failure": "connect_timeout"}
        result = q.review(self.doc, self.assets, self.limits)
        self.assertEqual(result["status"], "hold")
        self.assertEqual(result["transports"]["lan"]["streak"], 9)
        self.assertEqual(result["transports"]["tailnet"]["streak"], 10)
        recovery = copy.deepcopy(cycles[-1])
        recovery.update(cycle=11, start_ms=110000, end_ms=119000)
        for path in recovery["paths"].values():
            path["observed_at_ms"] += 10000
        cycles.append(recovery)
        self.assertEqual(q.review(self.doc, self.assets, self.limits)["status"], "ready_for_review")
        cycles[0]["controls"]["policy_restored"] = False
        self.assertEqual(q.review(self.doc, self.assets, self.limits)["status"], "hold")

    def test_negative_controls(self):
        for mutate in [
            lambda d: d.update(source="simulated"),
            lambda d: d.update(revision="old"),
            lambda d: d["participants"]["A"].update(physical=False),
            lambda d: d["participants"]["B"].update(lan_identity=False),
            lambda d: d["participants"]["C"]["digests"].pop("rcop"),
            lambda d: d["participants"]["D"].update(approved=False),
            lambda d: d["runs"].pop("lan"),
            lambda d: d["runs"]["tailnet"][-1]["controls"].pop("standalone_silent"),
            lambda d: d["runs"]["tailnet"][-1]["paths"].pop("B>A"),
        ]:
            trial = copy.deepcopy(self.doc)
            mutate(trial)
            self.assertEqual(q.review(trial, self.assets, self.limits)["status"], "hold")

    def test_bad_readings(self):
        for mutate in [
            lambda p: p.update(observed_at_ms=90000),
            lambda p: p.update(transport="lan"),
            lambda p: p.update(interface_bytes=0),
            lambda p: p["samples"][1].update(cpu=0),
            lambda p: p.update(failure="read_timeout"),
            lambda p: p["samples"][1].update(sequence=0),
            lambda p: p["samples"][0].update(cpu=None),
            lambda p: p["samples"][0].update(reference_cpu=False),
            lambda p: p["samples"][0].update(age_ms=5000),
            lambda p: p["samples"][1].update(reference_memory_bytes=0),
            lambda p: p["samples"][1].update(reference_cpu=95),
        ]:
            trial = copy.deepcopy(self.doc)
            mutate(trial["runs"]["tailnet"][-1]["paths"]["C>D"])
            self.assertEqual(q.review(trial, self.assets, self.limits)["status"], "hold")

    def test_cross_transport_replay_and_limits(self):
        trial = copy.deepcopy(self.doc)
        trial["runs"]["tailnet"] = copy.deepcopy(trial["runs"]["lan"])
        for cycle in trial["runs"]["tailnet"]:
            for row in cycle["paths"].values():
                row["transport"] = "tailnet"
        self.assertIn("overlapping_transport_windows",
                      q.review(trial, self.assets, self.limits)["gaps"])
        self.doc["runs"]["lan"][0]["paths"]["B>C"]["observed_at_ms"] += 110000
        self.assertEqual(q.review(self.doc, self.assets, self.limits)["status"], "hold")
        self.doc, _ = control()
        self.doc["limits"].update(cpu_points=100, memory_bytes=10**12)
        self.assertIn("unapproved_limits", q.review(self.doc, self.assets, self.limits)["gaps"])
        self.assertEqual(q.review(self.doc, self.assets, None)["status"], "hold")

    def test_duplicate_or_tampered_input(self):
        with self.assertRaises(ValueError):
            json.loads('{"A>B":1,"A>B":2}', object_pairs_hook=q.unique)
        with tempfile.TemporaryDirectory() as directory:
            bad = Path(directory) / "marker"
            bad.write_text("{}")
            with self.assertRaises(ValueError):
                q.inventory(bad)


if __name__ == "__main__":
    unittest.main()
