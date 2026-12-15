#!/usr/bin/env python3
"""Tests for read-only Mesh v1 toolkit adapters and PATH trap proof."""

from __future__ import annotations

import json
import os
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

PROTOCOL_DIR = Path(__file__).resolve().parent
ADAPTERS = PROTOCOL_DIR / "adapters.py"
FIXTURES = PROTOCOL_DIR / "fixtures" / "adapters"
SUMMARY_EXAMPLE = PROTOCOL_DIR / "examples" / "summary.json"

TRAP_NAMES = ("rcop", "resource-cop", "sleepi", "ops-mon", "ops-man", "meshd")


def run_adapter(toolkit: str, fixture: Path, env: dict[str, str] | None = None) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(
        [sys.executable, "-B", str(ADAPTERS), toolkit, str(fixture)],
        capture_output=True,
        env=env,
        check=False,
    )


class AdapterTests(unittest.TestCase):
    def test_four_toolkit_accept_outputs_and_unsupported_lists(self) -> None:
        # ops-mon
        p = run_adapter("ops-mon", FIXTURES / "ops-mon.json")
        self.assertEqual(p.returncode, 0)
        d = json.loads(p.stdout.decode("utf-8"))
        self.assertEqual(d["decision"], "accept")
        self.assertEqual(d["provider"], {"age_ms": 100, "cpu_percent": 18.5, "memory_available_bytes": 4294967296})
        self.assertEqual(d["unsupported"], ["ops-mon.io", "ops-mon.network", "ops-mon.process"])

        # resource-cop
        p = run_adapter("resource-cop", FIXTURES / "resource-cop.json")
        self.assertEqual(p.returncode, 0)
        d = json.loads(p.stdout.decode("utf-8"))
        self.assertEqual(d["provider"], {"age_ms": 200, "pressure": "normal"})
        self.assertEqual(
            d["unsupported"],
            ["resource-cop.admission", "resource-cop.capacity", "resource-cop.governor", "resource-cop.journal"],
        )

        # sleepi
        p = run_adapter("sleepi", FIXTURES / "sleepi.json")
        self.assertEqual(p.returncode, 0)
        d = json.loads(p.stdout.decode("utf-8"))
        self.assertEqual(d["provider"], {"age_ms": 250, "awake": 2, "asleep": 3})
        self.assertEqual(d["unsupported"], ["sleepi.action", "sleepi.wait"])

        # ops-man
        p = run_adapter("ops-man", SUMMARY_EXAMPLE)
        self.assertEqual(p.returncode, 0)
        d = json.loads(p.stdout.decode("utf-8"))
        self.assertEqual(d["decision"], "accept")
        self.assertEqual(d["view"], json.loads(SUMMARY_EXAMPLE.read_text(encoding="utf-8")))
        self.assertNotIn("ops-man", d["view"]["providers"])
        self.assertEqual(d["unsupported"], ["command", "ops-man.command"])

    def test_empty_fixtures_yield_null_provider(self) -> None:
        for toolkit in ("ops-mon", "resource-cop", "sleepi"):
            p = run_adapter(toolkit, FIXTURES / "empty.json")
            self.assertEqual(p.returncode, 0)
            d = json.loads(p.stdout.decode("utf-8"))
            self.assertIsNone(d["provider"])
            self.assertTrue(d["unsupported"])

    def test_private_fields_and_command_reject(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            for field in ("hostname", "path", "argv", "token", "journal", "service", "url", "pid"):
                f = Path(tmp) / f"{field}.json"
                f.write_text(json.dumps({"age_ms": 100, field: "x"}), encoding="utf-8")
                p = run_adapter("ops-mon", f)
                self.assertEqual(p.returncode, 2)
                self.assertEqual(p.stdout, b"")
                self.assertEqual(p.stderr, b"reason=private-field\n")

        p_cmd = run_adapter("ops-man", FIXTURES / "ops-man-command.json")
        self.assertEqual(p_cmd.returncode, 2)
        self.assertEqual(p_cmd.stdout, b"")
        self.assertEqual(p_cmd.stderr, b"reason=command\n")

    def test_path_trap_zero_invocations(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            trap_dir = Path(tmp) / "traps"
            trap_dir.mkdir()
            log_file = Path(tmp) / "trap.log"
            for name in TRAP_NAMES:
                trap = trap_dir / name
                trap.write_text(f"#!/bin/sh\necho {name} >> {log_file}\nexit 99\n", encoding="utf-8")
                trap.chmod(trap.stat().st_mode | stat.S_IXUSR)

            env = dict(os.environ)
            env["PATH"] = f"{trap_dir}:{env.get('PATH', '')}"

            for toolkit, fx in [
                ("ops-mon", FIXTURES / "ops-mon.json"),
                ("resource-cop", FIXTURES / "resource-cop.json"),
                ("sleepi", FIXTURES / "sleepi.json"),
                ("ops-man", SUMMARY_EXAMPLE),
            ]:
                p = run_adapter(toolkit, fx, env=env)
                self.assertEqual(p.returncode, 0)

            self.assertFalse(log_file.exists(), "Trap binary was unexpectedly invoked")


if __name__ == "__main__":
    unittest.main()
