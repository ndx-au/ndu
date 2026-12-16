"""Black-box P33 checks. Pass a workspace --bins output directory."""
import errno
import fcntl
import json
import os
from pathlib import Path
import pty
import select
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import time
import unittest

BIN = Path(sys.argv.pop(1)).resolve()
TOOLS = "ops-mon ops-man rcop resource-copd sleepi meshd ndx-dev-utils".split()


class Console(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        for name in TOOLS:
            os.link(BIN / name, self.root / name) if BIN.stat().st_dev == self.root.stat().st_dev else shutil.copy2(BIN / name, self.root / name)
        (self.root / "ndu").symlink_to("ndx-dev-utils")
        self.env = dict(HOME=str(self.root), XDG_CONFIG_HOME=str(self.root / "config"),
                        XDG_RUNTIME_DIR=str(self.root / "runtime"), TMPDIR=str(self.root),
                        PATH=f"{self.root}:/usr/bin:/bin", TERM="xterm", NO_COLOR="1")
        (self.root / "runtime").mkdir(mode=0o700)
        self.stub("ssh", "exit 255")

    def stub(self, name, script):
        path = self.root / name
        path.unlink(missing_ok=True)
        path.write_text("#!/bin/sh\n" + script + "\n")
        path.chmod(0o700)

    def invoke(self, *cmd):
        return subprocess.run(cmd, env=self.env, cwd=self.root, timeout=8,
                              stdin=subprocess.DEVNULL, capture_output=True)

    def agent(self, *cmd, codes=(0, 3, 4)):
        proc = self.invoke(*cmd, "--agent")
        self.assertIn(proc.returncode, codes, (cmd, proc.stderr, proc.stdout))
        self.assertFalse(proc.stderr)
        self.assertEqual(proc.stdout.count(b"\n"), 1)
        self.assertNotIn(b"\x1b", proc.stdout)
        data = json.loads(proc.stdout)
        self.assertEqual(data["schema_version"], 1)
        self.assertEqual(data["tool"], cmd[0])
        return data

    def test_shipped_skill_first_reads(self):
        import re
        skills = Path(__file__).resolve().parents[1] / "skills"
        paths = sorted(skills.glob("ndu*/SKILL.md"))
        self.assertEqual(len(paths), 7)
        for path in paths:
            with self.subTest(skill=path.parent.name):
                route = re.search(r"Prefer `([^`]+) --agent`", path.read_text())
                self.assertIsNotNone(route)
                args = route.group(1).split()
                result = self.agent(*args)
                self.assertTrue(result["capabilities"]["passive"])
                self.assertFalse((self.root / ".sleepi").exists())

    def test_entry_points(self):
        for name in [*TOOLS, "ndu"]:
            with self.subTest(tool=name):
                self.assertIn(b"--agent", self.invoke(name, "--help").stdout)
                self.agent(name)
        self.assertIsNone(self.agent("ndu", "build")["facts"]["build"]["ready"])
        self.assertIn("missing_config", str(self.agent("sleepi")["coverage_gaps"]))
        self.assertFalse((self.root / ".sleepi").exists())

    def test_refuse_before_dispatch(self):
        self.stub("ndu-build-ssh", "touch submitted")
        for cmd in ("ndu build test --worker builder", "rcop budget", "rcop run", "sleepi init",
                    "ops-man tui", "meshd enable", "resource-copd --disable-governor",
                    "ndx-dev-utils --install-skills"):
            self.agent(*cmd.split(), codes=(77,))
        self.assertFalse((self.root / "submitted").exists())
        self.assertFalse((self.root / ".sleepi").exists())
        self.agent("ops-man", "--probe-timeout-ms", "0", codes=(2,))

    def test_fleet_failure_and_legacy_shapes(self):
        path = self.root / "hosts.json"
        path.write_text(json.dumps({"version": 1, "hosts": [{"id": "old", "ssh": "old"}]}))
        args = ("ops-mon", "--sample-all", "--config", str(path))
        result = self.agent(*args, codes=(3,))
        self.assertTrue(any(g.get("host") == "old" for g in result["coverage_gaps"]))
        self.assertEqual(len(result["facts"]["ops-mon"]["hosts"]), 2)
        self.assertIn(str(path), result["next_actions"][0]["argv"])
        for cmd in [args, ("ops-mon", "--sample"), ("rcop", "snapshot", "--json"),
                    ("ops-man", "status", "--json"), ("meshd", "status", "--json")]:
            self.assertNotIn("next_actions", json.loads(self.invoke(*cmd).stdout))
        self.assertNotIn(b"Next:", self.invoke("meshd", "status").stdout)

    def test_probe_errors(self):
        self.stub("ops-man", """echo '{"error":"unsupported"}'
exit 2""")
        result = self.agent("ndu")
        self.assertNotIn("ops-man", result["facts"])
        self.assertFalse(any(a["argv"][0] == "ops-man" for a in result["next_actions"]))
        (self.root / "bad.json").write_text("{}")
        invalid = self.agent("sleepi", "--config", "bad.json", "status", codes=(4,))
        self.assertEqual(invalid["coverage_gaps"][0]["reason"], "invalid_config")
        history = self.agent("rcop", "incidents", "--history")
        self.assertIn("no_recorded_data", str(history["coverage_gaps"]))
        self.assertIn("active", self.agent("ndu", "status")["facts"]["ndu"])
        self.agent("rcop", "budget", "--json", codes=(77,))
        self.agent("ops-mon", "--unknown", codes=(2,))

    def test_exact_provider_actions_and_age(self):
        data = self.agent("rcop", "incidents", "--history")
        self.assertEqual(data["next_actions"][0]["argv"],
                         ["rcop", "incidents", "--history", "--last", "10", "--json"])
        self.stub("rcop", """echo '{"schema_version":1,"availability":"online","freshness":"fresh","sample_age_ms":10000,"admission":{"decision":"deny"}}'""")
        stale = self.agent("ndu")
        self.assertEqual(stale["facts"]["rcop"]["freshness"], "stale")
        self.assertFalse(any(a["source"] == "rcop" for a in stale["anomalies"]))
        self.stub("rcop", """echo '{"schema_version":1,"availability":"online","freshness":"fresh","sample_age_ms":null,"admission":{"decision":"deny"}}'""")
        missing = self.agent("ndu")
        self.assertEqual(missing["facts"]["rcop"]["freshness"], "unknown")
        self.assertFalse(any(a["source"] == "rcop" for a in missing["anomalies"]))
        self.stub("ops-mon", """echo '{"version":1,"age_ms":10000,"io_pressure_percent":81}'""")
        stale = self.agent("ndu")
        self.assertNotIn("ops-mon", stale["facts"])
        self.assertFalse(stale["anomalies"])

    def test_partial_timeout(self):
        self.stub("ssh", "sleep 5")
        (self.root / "profile").write_text('{"version":1,"hosts":[{"id":"slow","ssh":"slow"}]}')
        result = self.agent("ops-mon", "--sample-all", "--config", "profile",
                            "--probe-timeout-ms", "750", codes=(3,))
        hosts = result["facts"]["ops-mon"]["hosts"]
        self.assertEqual(hosts[0]["freshness"], "fresh")
        self.assertEqual(hosts[1]["outcome"], "timeout")

    def test_deadline(self):
        self.stub("ops-man", "sleep 10")
        start = time.monotonic()
        result = self.agent("ndu", "--probe-timeout-ms", "200")
        self.assertLess(time.monotonic() - start, 3)
        self.assertIn({"source": "ops-man", "reason": "timeout"}, result["coverage_gaps"])

    def test_storm(self):
        self.stub("ops-mon", """if [ "$1" = --local-groups-json ]; then
echo '{"groups":[{"largest_process":"rustc","pgid":41}]}'
else
echo '{"version":1,"hosts":[{"id":"old","freshness":"stale","sampled_at_unix_ms":1,"sample":{"io_pressure_percent":90}},{"id":"local","source":"local","freshness":"fresh","sampled_at_unix_ms":'$(date +%s%3N)',"sample":{"memory_pressure_percent":32,"io_pressure_percent":0}}]}'
fi""")
        result = self.agent("ndu")
        self.assertTrue(any(a["metric"] == "memory_pressure_percent" for a in result["anomalies"]))
        self.assertFalse(any(a["host"] == "old" for a in result["anomalies"]))
        readings = result["facts"]["ops-mon"]["hosts"]
        self.assertIsNone(readings[0]["sample"])
        fleet = result["facts"]["ops-mon"]
        self.assertEqual(readings[1]["sample"][fleet["columns"].index("io_pressure_percent")], 0)
        self.assertEqual(fleet["states"]["zero"], "live_zero")
        self.assertFalse(result["next_actions"][0]["mutates"])

    def terminal(self, cmd, width, height, keys, expected=0):
        master, slave = pty.openpty()
        self.addCleanup(os.close, master)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
        with subprocess.Popen(cmd, cwd=self.root, env=self.env, stdin=slave,
                              stdout=slave, stderr=slave) as child:
            os.close(slave)
            buf = bytearray()
            try:
                for key in keys:
                    until = time.monotonic() + .45
                    while time.monotonic() < until and child.poll() is None:
                        if select.select([master], [], [], .04)[0]:
                            try:
                                buf.extend(os.read(master, 65536))
                            except OSError:
                                break
                    if child.poll() is None:
                        os.write(master, key)
                child.wait(timeout=3)
                # A fast command can exit before the first poll. Drain the
                # terminal queue even if its writer has already closed.
                while select.select([master], [], [], 0)[0]:
                    try:
                        chunk = os.read(master, 65536)
                    except OSError as exc:
                        if exc.errno == errno.EIO:
                            break
                        raise
                    if not chunk:
                        break
                    buf.extend(chunk)
                self.assertEqual(child.returncode, expected, bytes(buf[-400:]))
            finally:
                if child.poll() is None:
                    child.kill()
            return bytes(buf)

    def test_terminals_never_start_mesh(self):
        self.stub("meshd", "touch invoked")
        for cmd in [["ops-mon"], ["ops-man", "tui"], ["rcop", "tui"]]:
            for w, h in [(24, 8), (40, 12), (80, 24), (120, 36)]:
                with self.subTest(cmd=cmd, width=w):
                    out = self.terminal(cmd, w, h, [b"h", b"H", b"2", b"q"])
                    self.assertNotIn(b"Resize", out)
                    self.assertIn(b"hints", out)
                    self.assertNotIn(b"38;2;", out)
                    if w == 24:
                        self.assertIn({"ops-man": b"ops-man", "ops-mon": b"--agent", "rcop": b"snapshot"}[cmd[0]], out)
                    self.assertFalse((self.root / "invoked").exists())

    def test_invalid_multi_host_hint(self):
        cmd = ["ops-man", "status", "--host", "fake", "--host", "other"]
        output = self.terminal(cmd, 80, 24, [b""], expected=self.invoke(*cmd).returncode)
        self.assertIn(b"Next: ops-man --help", output)
        self.assertNotIn(b"doctor --host", output)

    def test_config_failure_hint(self):
        path = "bad file.json"
        (self.root / path).write_text("{}")
        cmd = ["sleepi", "--config", path, "status"]
        self.assertNotIn(b"Next:", self.invoke(*cmd).stdout)
        output = self.terminal(cmd, 80, 24, [b""], expected=1)
        self.assertIn(b"sleepi --validate-config 'bad file.json'", output)

    def test_footer(self):
        self.assertIn(b"Next:", self.terminal(["meshd", "status"], 80, 24, [b""]))
        self.assertNotIn(b"Next:", self.terminal(["meshd", "status", "--no-hints"], 80, 24, [b""]))
        self.env["NDU_NO_HINTS"] = "1"
        self.assertNotIn(b"Next:", self.terminal(["meshd", "status"], 80, 24, [b""]))


if __name__ == "__main__":
    unittest.main()
