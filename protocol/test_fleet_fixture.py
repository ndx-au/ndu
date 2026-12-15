"""Exercise the P04 producer and each reader through separate CLI processes."""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from fleet_compatibility import fixture_candidates, load_matrix

FLEET = Path(__file__).with_name("fleet_fixture.py")
TOOLS = ("ops-mon", "resource-cop", "sleepi", "ops-man", "systemctl", "tailscale", "wake", "cancel")
FIELDS = {
    "ops-mon": {"age_ms", "cpu_percent", "memory_available_bytes"},
    "resource-cop": {"age_ms", "pressure"},
    "sleepi": {"age_ms", "awake", "asleep"},
}
SECRET = "private-fixture-host"


class FleetFixtureTests(unittest.TestCase):
    def run_cli(self, *args, stdin=None, env=None):
        result = subprocess.run([sys.executable, "-B", str(FLEET), *map(str, args)],
                                input=stdin, capture_output=True, env=env, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, b"")
        return json.loads(result.stdout)

    def assert_valid_projection(self, providers, fields):
        self.assertEqual(set(providers), set(fields))
        for name, provider in providers.items():
            self.assertEqual(set(provider), fields[name])

    def test_one_producer_and_independent_viewer_processes(self):
        source = self.run_cli("produce")
        self.assertEqual(source["evidence"], "fixture")
        self.assert_valid_projection(source["mesh"]["providers"], FIELDS)

        for tool in FIELDS:
            single = self.run_cli("produce", *(
                part for other in FIELDS if other != tool for part in ("--without", other)
            ))
            self.assert_valid_projection(single["mesh"]["providers"], {tool: FIELDS[tool]})

        before, after = self.run_cli("simulate", "--viewer", "ops-mon"), self.run_cli("simulate", "--viewer", "ops-man")
        both = self.run_cli("simulate")
        self.assertEqual(before["producer"], source)
        self.assertEqual(after["producer"], source)
        self.assertEqual(both["producer"], source)
        self.assertEqual(set(before["viewers"]), {"ops-mon"})
        self.assertEqual(set(after["viewers"]), {"ops-man"})
        for viewer in ("ops-mon", "ops-man"):
            result = self.run_cli("view", viewer, stdin=json.dumps(source).encode())
            self.assertEqual(result, both["viewers"][viewer])
            self.assertEqual(result["origin"], "mesh")
            self.assertEqual(result["viewer"], viewer)
            self.assert_valid_projection(result["summary"]["values"],
                                         {tool: fields - {"age_ms"} for tool, fields in FIELDS.items()})

    def test_provider_and_mesh_failures_preserve_local_sampling(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            stale = folder / "stale.json"
            stale.write_text('{"age_ms":15001,"pressure":"normal"}')
            malformed = folder / "truncated.json"
            malformed.write_text('{"age_ms":')
            failed = self.run_cli("simulate", "--source", f"resource-cop={stale}", "--source",
                                  f"sleepi={malformed}")
            self.assertEqual(failed["producer"]["sources"], {
                "ops-mon": {"state": "fresh"}, "resource-cop": {"state": "stale"},
                "sleepi": {"state": "malformed", "reason": "malformed"},
            })
            for viewer in failed["viewers"].values():
                self.assertEqual(viewer["summary"]["freshness"]["resource-cop"], "stale")
                self.assertNotIn("sleepi", viewer["summary"]["values"])

            candidates = fixture_candidates(load_matrix())
            candidates["resource-cop-provider"]["version"] = "0.3.0"
            candidates["ops-mon-viewer"]["capabilities"] = []
            participants = folder / "participants.json"
            participants.write_text(json.dumps(candidates))
            partial = self.run_cli("simulate", "--without", "sleepi", "--participants", participants)
            self.assertEqual(partial["producer"]["sources"]["sleepi"], {"state": "missing"})
            self.assertEqual(partial["producer"]["sources"]["resource-cop"],
                             {"state": "incompatible", "reason": "out-of-range"})
            self.assertEqual(set(partial["producer"]["mesh"]["providers"]), {"ops-mon"})
            self.assertEqual(partial["viewers"]["ops-mon"]["origin"], "local")
            self.assertEqual(partial["viewers"]["ops-man"]["origin"], "mesh")

        offline = self.run_cli("simulate", "--no-mesh", "--without", "sleepi")
        self.assertIsNone(offline["producer"]["mesh"])
        self.assertEqual(set(offline["producer"]["local"]["providers"]), {"ops-mon", "resource-cop"})
        for viewer in offline["viewers"].values():
            self.assertEqual(viewer["origin"], "local")
            self.assertEqual(set(viewer["summary"]["values"]), {"ops-mon", "resource-cop"})

    def test_reject_protected_ingress_without_toolkit_calls(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            traps = folder / "traps"
            traps.mkdir()
            log = folder / "trap.log"
            for tool in TOOLS:
                trap = traps / tool
                trap.write_text('#!/bin/sh\nprintf "%s\\n" "$0" >> "$P04_TRAP_LOG"\nexit 99\n')
                trap.chmod(0o700)
            env = dict(os.environ, PATH=f"{traps}{os.pathsep}{os.environ['PATH']}", P04_TRAP_LOG=str(log))
            fault = folder / "fault.json"
            for name, bad, reason in (
                ("hostname", SECRET, "private-field"),
                ("op", "wake", "command"),
            ):
                with self.subTest(field=name):
                    fault.write_text(json.dumps({"age_ms": 1, "awake": 2, name: bad}))
                    baseline = self.run_cli("simulate", env=env)
                    self.assert_valid_projection(baseline["producer"]["mesh"]["providers"], FIELDS)
                    result = self.run_cli("simulate", "--source", f"sleepi={fault}", env=env)
                    self.assertEqual(result["producer"]["sources"]["sleepi"],
                                     {"state": "malformed", "reason": reason})
                    for origin in ("local", "mesh"):
                        self.assert_valid_projection(result["producer"][origin]["providers"],
                                                     {tool: FIELDS[tool] for tool in ("ops-mon", "resource-cop")})
                    self.assertNotIn(SECRET, json.dumps(result))
                    self.assertTrue(all("sleepi" not in view["summary"]["values"]
                                        for view in result["viewers"].values()))
            self.assertFalse(log.exists())


if __name__ == "__main__":
    unittest.main()
