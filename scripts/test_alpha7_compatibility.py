"""Linux-only black-box controls for the exact alpha.6 and alpha.7 Resource Cop binaries."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest

from qualify_alpha7 import candidate_pin, inventory


@unittest.skipUnless(__name__ == "__main__", "requires verified Linux release binaries")
class Compatibility(unittest.TestCase):
    def setUp(self):
        job = tempfile.TemporaryDirectory()
        self.addCleanup(job.cleanup)
        self.root = Path(job.name)
        self.env = dict(HOME=job.name, TMPDIR=job.name, XDG_STATE_HOME=job.name,
                        PATH=f"{job.name}:/usr/bin:/bin", NDU_MESH_DISABLED="1")
        for name in ("rcop", "resource-copd"):
            asset = name + "-linux-x86_64"
            path = self.root / name
            shutil.copyfile(args.suite / asset, path)
            self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(), assets[asset])
            path.chmod(0o700)

    def invoke(self, *cmd):
        return subprocess.run(cmd, env=self.env, cwd=self.root, capture_output=True,
                              timeout=8, stdin=subprocess.DEVNULL)

    def test_history(self):
        old = self.root / "alpha6"
        shutil.copyfile(args.alpha6, old)
        old.chmod(0o700)
        self.assertEqual(hashlib.sha256(old.read_bytes()).hexdigest(),
                         "d241edf52b2847ace1396ee264f7e7ae110646d4c1f7dde5f6bff09a7837d1bb")
        history = ["incidents", "--history", "--json"]
        path = self.root / "resource-cop/incidents/history-v1.ring"
        previous = self.invoke(old, *history)
        self.assertEqual(previous.returncode, 1)
        self.assertIn("error", json.loads(previous.stdout))
        for data in (None, b"", b"corrupt"):
            if data is not None:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            result = self.invoke("rcop", *history)
            doc = json.loads(result.stdout)
            self.assertEqual(result.returncode, 1 if data else 0)
            self.assertEqual(doc["status"], "corrupt" if data else "no_recorded_data")
            if not data:
                self.assertEqual(doc["records"], [])
                agent = self.invoke("rcop", "incidents", "--history", "--agent")
                self.assertEqual(agent.returncode, 3)
                self.assertIn({"reason": "no_recorded_data", "source": "rcop"},
                              json.loads(agent.stdout)["coverage_gaps"])
            self.assertEqual(path.read_bytes() if path.exists() else None, data)

    def test_guard(self):
        stub = self.root / "systemd-run"
        stub.write_text("#!/bin/sh\nexit 1\n")
        stub.chmod(0o700)
        socket = self.root / "resource-cop/daemon.sock"
        server = subprocess.Popen(["resource-copd", "--socket", socket,
                                   "--incidents-dir", self.root / "incidents"],
                                  env=self.env, cwd=self.root, stdout=subprocess.DEVNULL,
                                  stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL)
        cli = ["rcop", "--socket", socket]
        try:
            deadline = time.monotonic() + 5
            while not socket.exists() and time.monotonic() < deadline:
                time.sleep(.02)
            self.assertEqual(self.invoke(*cli, "ping").returncode, 0)
            pairs = ("for i in 1 2; do python3 -c 'import time;time.sleep(.15);"
                     "b=bytearray(32*1024*1024);time.sleep(.6)' & done; ")
            for cap, script, code in [
                    ("64M", "sleep .1; exit 7", 7),
                    ("16M", "exec python3 -c 'import time;b=bytearray(48*1024*1024);time.sleep(.5)'", 137),
                    ("56M", pairs + "wait", 137), ("56M", pairs + "exit 0", 137)]:
                with self.subTest(script=script):
                    child = self.invoke(*cli, "run", "--profile", "test", "--ram", cap,
                                        "--report-json", "--", "sh", "-c", script)
                    self.assertEqual(child.returncode, code, child.stderr)
                    report = json.loads(child.stderr.splitlines()[-1])
                    self.assertEqual(report["memory_guard"], "sampled_group_rss")
                    self.assertEqual(report["isolation_mode"], "direct-fallback")
                    self.assertEqual(report["exit_code"], code)
                    self.assertIs(report["oom_killed"], code == 137)
                    self.assertEqual(self.invoke(*cli, "ping").returncode, 0)
        finally:
            server.terminate()
            try:
                server.wait(timeout=3)
            except subprocess.TimeoutExpired:
                server.kill()
                server.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", type=Path)
    parser.add_argument("alpha6", type=Path)
    parser.add_argument("--candidate", type=Path, help="trusted private trial pin")
    args = parser.parse_args()
    pin = candidate_pin(args.candidate) if args.candidate else None
    assets = inventory(args.suite / "ndu-consolidated-v1.json", pin)
    unittest.main(argv=[__file__], verbosity=2)
