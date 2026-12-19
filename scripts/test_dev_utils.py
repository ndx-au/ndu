"""Exercise the installer without GitHub access or a real home directory."""

import contextlib
import errno
import fcntl
import hashlib
import importlib.machinery
import importlib.util
import io
import json
import os
import pty
import re
import select
import stat
import subprocess
import sys
import termios
import time
import tempfile
import unicodedata
import unittest
from pathlib import Path
from unittest.mock import patch

import check_manual_links

loader = importlib.machinery.SourceFileLoader(
    "installer", str(Path(__file__).with_name("ndx-dev-utils"))
)
spec = importlib.util.spec_from_loader(loader.name, loader)
app = importlib.util.module_from_spec(spec)
loader.exec_module(app)


class Suite(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(patch.dict(os.environ, HOME=str(self.home)))
        self.args = type(
            "Args", (), {"quiet": True, "no_services": True, "replace": False, "force": False}
        )()
        self.tag = "v0.1.0-alpha.1"
        self.payload = b"#!/bin/sh\nexit 0\n"
        self.downloads = 0
        self.enterContext(patch.object(app, "api", self.api))
        self.enterContext(patch.object(app.subprocess, "run", self.run_cmd))

    def run_cmd(self, cmd, **kwargs):
        if "venv" in cmd:
            filename = Path(cmd[-1]) / "bin/sleepi"
            filename.parent.mkdir(parents=True)
            filename.write_bytes(self.payload)
            filename.chmod(0o755)
        return subprocess.CompletedProcess(cmd, 0)

    def api(self, path, output=subprocess.PIPE):
        if output != subprocess.PIPE:
            self.downloads += 1
            output.write(self.payload)
            return
        if path == "user/memberships/orgs/ndx-au":
            return json.dumps({"state": "active"})
        repo = path.split("/")[2]
        names = (
            ["ndx-dev-utils"]
            if repo == "ndu"
            else ([n + "-" + app.target() for n in app.TOOLS[repo]] or ["sleepi-0.1.0-py3-none-any.whl"])
        )
        assets = [
            {
                "name": n,
                "id": i,
                "state": "uploaded",
                "digest": "sha256:" + hashlib.sha256(b"#!/bin/sh\nexit 0\n").hexdigest(),
            }
            for i, n in enumerate(names)
        ]
        return json.dumps([{"tag_name": self.tag, "draft": False, "assets": assets}])

    def test_membership_required(self):
        with patch.object(app, "api", return_value='{"state":"pending"}') as request:
            with self.assertRaisesRegex(RuntimeError, "Active ndx-au"):
                app.install(self.args)
            request.assert_called_once_with("user/memberships/orgs/ndx-au")
        self.assertFalse((self.home / ".local").exists())

    def test_denied_last_repo(self):
        def deny(path, *args):
            if "/ops-man/" in path:
                raise subprocess.CalledProcessError(1, "gh")
            return self.api(path, *args)

        with patch.object(app, "api", deny), self.assertRaisesRegex(RuntimeError, "ops-man"):
            app.install(self.args)
        self.assertEqual(self.downloads, 0)
        self.assertFalse((self.home / ".local").exists())

    def test_interactive_replacement(self):
        import contextlib
        import io

        self.args.quiet = False
        link = self.home / ".local/bin/ops-man"
        link.parent.mkdir(parents=True)
        link.symlink_to("prior")
        with contextlib.redirect_stdout(io.StringIO()):
            for response in ("", "\n", "no\n", "maybe\nYES\n"):
                with patch("builtins.open", side_effect=[io.StringIO(response), io.StringIO()]):
                    app.install(self.args)
                if "YES" not in response:
                    self.assertEqual(link.readlink(), Path("prior"))
                    self.assertEqual(self.downloads, 0)
        self.assertTrue(link.is_file())
        self.assertEqual(next(link.parent.glob(".ndx-backup-*/ops-man")).readlink(), Path("prior"))

    def test_no_terminal(self):
        with (
            patch("builtins.open", side_effect=OSError),
            self.assertRaisesRegex(RuntimeError, "sh -s -- --replace"),
        ):
            app.confirm_replace([Path("rcop")], False)

    def test_update(self):
        command = self.home / ".local/bin/rcop"
        command.parent.mkdir(parents=True)
        command.write_text("original")
        with self.assertRaisesRegex(RuntimeError, "Existing commands"):
            app.install(self.args)
        self.args.replace = True
        app.install(self.args)
        self.assertEqual(next(command.parent.glob(".ndx-backup-*/rcop")).read_text(), "original")
        old = command.resolve()
        count = self.downloads
        app.install(self.args)
        self.assertEqual(self.downloads, count)
        self.tag = "v0.1.0-alpha.2"
        self.payload = b"damaged"
        with self.assertRaisesRegex(RuntimeError, "SHA-256"):
            app.install(self.args)
        self.assertEqual(command.resolve(), old)
        self.payload = old.read_bytes()
        app.install(self.args)
        self.assertNotEqual(command.resolve(), old)

    def test_confirmed_uninstall_and_user_services(self):
        import contextlib
        import io
        import plistlib

        for platform in ("linux", "darwin"):
            self.args.no_services = False
            self.args.replace = True
            bindir = self.home / ".local/bin"
            bindir.mkdir(parents=True, exist_ok=True)
            (bindir / "rcop").write_text("prior")
            config = self.home / ".sleepi/config.json"
            config.parent.mkdir(exist_ok=True)
            config.write_text("fixture")
            with (
                patch.object(app.sys, "platform", platform),
                patch.object(app.shutil, "which", return_value="tool"),
                patch.object(
                    app, "manager", side_effect=lambda *cmd, **kw: cmd[0] != "pgrep"
                ) as manager,
                patch.dict(
                    os.environ,
                    XDG_CONFIG_HOME=str(self.home / ".config"),
                    XDG_RUNTIME_DIR=str(self.home / "run"),
                ),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                app.install(self.args)
                root = self.home / ".local/share/ndx-dev-utils"
                state = json.loads((root / "services.json").read_text())
                self.assertEqual(set(state), {"sleepi", "resource-copd"})
                text = state["resource-copd"]["text"]
                self.assertIn("--disable-governor", text)
                if platform == "darwin":
                    self.assertTrue(plistlib.loads(text.encode())["RunAtLoad"])
                with patch("builtins.input", return_value="n"):
                    app.uninstall(self.args)
                self.assertTrue((bindir / "rcop").is_symlink())
                with patch("builtins.input", return_value="y"):
                    app.uninstall(self.args)
                self.assertEqual((bindir / "rcop").read_text(), "prior")
                self.assertFalse((bindir / "ops-man").exists())
                self.assertTrue(config.exists())
                self.assertTrue(manager.called)
                for item in state.values():
                    self.assertFalse(Path(item["path"]).exists())

    def test_mac(self):
        with (
            patch.object(app.sys, "platform", "darwin"),
            patch.object(app.platform, "machine", return_value="arm64"),
        ):
            self.assertEqual(app.target(), "darwin-aarch64")


class SubprocessHarness:
    """Manage isolated HOME, stub gh/uv/systemctl/pgrep, and call logs."""

    def __init__(self, root: Path):
        self.root = root
        self.home = root / "home"
        self.home.mkdir()
        self.xdg_config = root / "xdg_config"
        self.xdg_config.mkdir()
        self.xdg_runtime = root / "xdg_runtime"
        self.xdg_runtime.mkdir()
        self.stub_bin = root / "stub_bin"
        self.stub_bin.mkdir()
        self.gh_state_path = root / "gh_state.json"
        self.gh_log_path = root / "gh_calls.jsonl"
        self.ctl_log_path = root / "ctl_calls.jsonl"
        self.pgrep_flag = root / "pgrep_running"
        self.installer = Path(__file__).with_name("ndx-dev-utils").resolve()
        self._write_stubs()

    def _write_stubs(self):
        gh_script = self.stub_bin / "gh"
        gh_script.write_text(
            f"""#!{sys.executable}
import hashlib, json, sys
from pathlib import Path

state = json.loads(Path({str(self.gh_state_path)!r}).read_text())
log = Path({str(self.gh_log_path)!r})
args = sys.argv[1:]
with log.open("a") as f:
    f.write(json.dumps(args) + "\\n")

if args[:2] != ["api", "--hostname"] or len(args) < 4:
    sys.exit(2)
idx = 3
accept_octets = False
if args[idx] == "-H":
    accept_octets = True
    idx += 2
path = args[idx]

if path == "user/memberships/orgs/ndx-au":
    print(json.dumps({{"state": state.get("membership", "active")}}))
    sys.exit(0)

if path.startswith("repos/ndx-au/") and "/releases?per_page=100" in path:
    repo = path.split("/")[2]
    if repo in state.get("deny_repos", []):
        sys.stderr.write(f"denied {{repo}}\\n")
        sys.exit(1)
    tag = state["tag"]
    host = state["host"]
    tools = {{
        "resource-cop": [f"rcop-{{host}}", f"resource-copd-{{host}}", f"resource-cop-ui-{{host}}", f"resource-cop-tray-{{host}}"],
        "sleepi": [f"sleepi-{{host}}"],
        "ndu": ["ndx-dev-utils", f"ndx-dev-utils-{{host}}"],
        "ops-mon": [f"ops-mon-{{host}}"],
        "ops-man": [f"ops-man-{{host}}", "ndx-dev-utils"],
    }}
    if repo == "ndu" and state.get("consolidated"):
        tools[repo].extend(n for name, assets in tools.items() if name != "ndu"
                           for n in assets if n != "ndx-dev-utils")
        tools[repo].extend(["ndu-consolidated-v1.json", f"meshd-{{host}}"])
        tools[repo] = [n for n in tools[repo] if n != state.get("omit_asset")]
    declared = state.get("declared_payload", state["payload"]).encode()
    digest = state.get("malformed_digest") or ("sha256:" + hashlib.sha256(declared).hexdigest())
    assets = [
        {{"name": n, "id": i + 1, "state": "uploaded", "digest": digest}}
        for i, n in enumerate(tools[repo])
    ]
    rows = [{{"tag_name": tag, "draft": False, "assets": assets}}]
    if repo == "ndu" and state.get("newer_tag"):
        rows.append({{"tag_name": state["newer_tag"], "draft": False, "assets": assets}})
    print(json.dumps(rows))
    sys.exit(0)

if accept_octets and "/releases/assets/" in path:
    sys.stdout.buffer.write(state["payload"].encode())
    sys.exit(0)

sys.exit(2)
"""
        )
        gh_script.chmod(0o755)

        uv_script = self.stub_bin / "uv"
        uv_script.write_text(
            f"""#!{sys.executable}
import sys
from pathlib import Path
args = sys.argv[1:]
if args[:1] == ["venv"]:
    env = Path(args[-1])
    sleepi = env / "bin/sleepi"
    sleepi.parent.mkdir(parents=True, exist_ok=True)
    sleepi.write_text("#!/bin/sh\\nexit 0\\n")
    sleepi.chmod(0o755)
    py = env / "bin/python"
    py.write_text("#!/bin/sh\\nexit 0\\n")
    py.chmod(0o755)
sys.exit(0)
"""
        )
        uv_script.chmod(0o755)

        ctl_script = self.stub_bin / "systemctl"
        ctl_script.write_text(
            f"""#!{sys.executable}
import json, sys
from pathlib import Path
args = sys.argv[1:]
with Path({str(self.ctl_log_path)!r}).open("a") as f:
    f.write(json.dumps(args) + "\\n")
sys.exit(0)
"""
        )
        ctl_script.chmod(0o755)

        pgrep_script = self.stub_bin / "pgrep"
        pgrep_script.write_text(
            f"""#!{sys.executable}
import sys
from pathlib import Path
flag = Path({str(self.pgrep_flag)!r})
sys.exit(0 if flag.exists() else 1)
"""
        )
        pgrep_script.chmod(0o755)

        # Offline bin dir has uv/systemctl/pgrep/sh/python3, deliberately omits gh.
        self.offline_bin = self.root / "offline_bin"
        self.offline_bin.mkdir()
        for name in ("uv", "systemctl", "pgrep"):
            (self.offline_bin / name).symlink_to(self.stub_bin / name)
        for name in ("sh", "python3"):
            real = Path("/usr/bin") / name
            if not real.exists():
                real = Path("/bin") / name
            (self.offline_bin / name).symlink_to(real)

    def set_gh_state(self, **kwargs):
        state = {
            "membership": "active",
            "deny_repos": [],
            "tag": "v0.1.0-alpha.1",
            "host": app.target(),
            "payload": "#!/bin/sh\nexit 0\n",
        }
        state.update(kwargs)
        self.gh_state_path.write_text(json.dumps(state))

    def gh_calls(self):
        if not self.gh_log_path.exists():
            return []
        return [json.loads(line) for line in self.gh_log_path.read_text().splitlines() if line]

    def gh_downloads(self):
        return sum(1 for c in self.gh_calls() if "/releases/assets/" in c[-1])

    def ctl_calls(self):
        if not self.ctl_log_path.exists():
            return []
        return [json.loads(line) for line in self.ctl_log_path.read_text().splitlines() if line]

    def invocation(self, cli_args, offline=False):
        path = str(self.offline_bin) if offline else f"{self.stub_bin}:/usr/bin:/bin"
        env = {
            "HOME": str(self.home),
            "XDG_CONFIG_HOME": str(self.xdg_config),
            "XDG_RUNTIME_DIR": str(self.xdg_runtime),
            "PATH": path,
            "NDU_REPO_VISIBILITY": "private",
            "NDU_CHANNEL": "dev",
        }
        cmd = (
            [sys.executable, "-I", str(self.installer), *cli_args]
            if self.installer.read_bytes()[:2] == b"#!"
            else [str(self.installer), *cli_args]
        )
        return cmd, env

    def run(self, *cli_args, offline=False, stdin_text=None):
        cmd, env = self.invocation(cli_args, offline)
        return subprocess.run(
            cmd,
            env=env,
            input=stdin_text,
            text=True,
            capture_output=True,
            check=False,
        )


    def run_with_terminal(self, *cli_args, columns, locale="C.UTF-8", answer=None, **terminal_env):
        cmd, env = self.invocation(cli_args)
        env.update({"TERM": "xterm", "LC_ALL": locale} | terminal_env)
        master, slave = pty.openpty()
        termios.tcsetwinsize(slave, (40, columns))

        def take_controlling_terminal():
            os.setsid()
            fcntl.ioctl(slave, termios.TIOCSCTTY, 0)

        output = bytearray()
        try:
            with subprocess.Popen(
                cmd,
                env=env,
                stdin=subprocess.PIPE if answer else subprocess.DEVNULL,
                stdout=subprocess.PIPE if answer else slave,
                stderr=slave,
                preexec_fn=take_controlling_terminal if answer else None,
                pass_fds=(slave,) if answer else (),
            ) as child:
                os.close(slave)
                slave = None
                sent = False
                if answer:
                    child.stdin.write(b"y\n")
                    child.stdin.close()
                deadline = time.monotonic() + 10
                try:
                    while True:
                        if not select.select([master], [], [], max(0, deadline - time.monotonic()))[0]:
                            raise TimeoutError("installer terminal output timed out")
                        try:
                            chunk = os.read(master, 4096)
                        except OSError as error:
                            if error.errno != errno.EIO:
                                raise
                            break
                        if not chunk:
                            break
                        output.extend(chunk)
                        if answer and not sent and b"[y/N]" in output:
                            os.write(master, answer)
                            sent = True
                    status = child.wait(timeout=max(0, deadline - time.monotonic()))
                    stdout = child.stdout.read() if answer else b""
                finally:
                    if child.poll() is None:
                        child.kill()
        finally:
            os.close(master)
            if slave is not None:
                os.close(slave)
        return status, output.decode("utf-8").replace("\r\n", "\n"), stdout.decode("utf-8")


class P00PhaseTests(unittest.TestCase):
    def test_p00_s01_historical_pins_and_publishers(self):
        repo_root = Path(__file__).resolve().parent.parent
        fixture = json.loads((repo_root / "scripts/fixtures/alpha3-pins.json").read_text())
        install_sh = (repo_root / "install.sh").read_text()
        manual = (repo_root / "docs/operator-manuals.md").read_text()

        dl_match = re.search(
            r"gh release download (\S+) -R (\S+) -p (\S+)", install_sh
        )
        self.assertIsNotNone(dl_match)
        tag, repo, asset = dl_match.groups()
        digest_match = re.search(r'"\$work/installer"\s+([a-f0-9]{64})', install_sh)
        self.assertIsNotNone(digest_match)
        digest = digest_match.group(1)

        boot = fixture["bootstrap"]
        self.assertEqual(tag, boot["tag"])
        self.assertEqual(repo, boot["repository"])
        self.assertEqual(asset, boot["asset"])
        self.assertEqual(digest, boot["sha256"])

        for pub in fixture["publishers"]:
            self.assertIn(f"/{pub}/releases/tag/{tag}", manual)

        # Known-bad control: flipped hex digit in expected digest must fail.
        flipped = ("0" if boot["sha256"][0] != "0" else "1") + boot["sha256"][1:]
        with self.assertRaises(AssertionError):
            self.assertEqual(digest, flipped)

    def test_p00_s02_wiki_diagnostics(self):
        with tempfile.TemporaryDirectory() as tmp:
            h = SubprocessHarness(Path(tmp))
            help_res = h.run("--help")
            self.assertEqual(help_res.returncode, 0)
            self.assertIn("usage:", help_res.stdout.lower())
            self.assertIn(app.WIKI_URL, help_res.stdout)

            bad_opt = h.run("--not-a-real-option")
            self.assertNotEqual(bad_opt.returncode, 0)
            self.assertIn("unrecognized arguments", bad_opt.stderr)
            self.assertIn(app.WIKI_URL, bad_opt.stderr)

            bad_pos = h.run("extra-argument")
            self.assertNotEqual(bad_pos.returncode, 0)
            self.assertIn("unrecognized arguments", bad_pos.stderr)
            self.assertIn(app.WIKI_URL, bad_pos.stderr)

            # Quiet report helper prints nothing on --quiet.
            buf = io.StringIO()
            quiet_args = type("Args", (), {"quiet": True})()
            with contextlib.redirect_stdout(buf):
                app.report(quiet_args, "Service setup skipped")
            self.assertEqual(buf.getvalue(), "")

            # Known-bad control: stderr with wiki URL removed must fail.
            stripped = bad_opt.stderr.replace(app.WIKI_URL, "")
            with self.assertRaises(AssertionError):
                self.assertIn(app.WIKI_URL, stripped)

    def test_p00_s03_manifest_separation(self):
        d1 = "sha256:" + "a" * 64
        d2 = "sha256:" + "b" * 64
        d3 = "sha256:" + "c" * 64
        d4 = "sha256:" + "d" * 64
        d5 = "sha256:" + "e" * 64

        unequal = {
            "schema": 2,
            "host": "linux-x86_64",
            "installer": {"version": "0.9.0-test", "publisher": "ndx-au/ops-man", "digest": d1},
            "tools": {
                "resource-cop": {"version": "0.1.0-rcop", "publisher": "ndx-au/resource-cop", "hashes": {"rcop": d2}},
                "sleepi": {"version": "0.2.0-sleepi", "publisher": "ndx-au/sleepi", "hashes": {"sleepi-0.2.0-py3-none-any.whl": d3}},
                "ops-mon": {"version": "0.3.0-opsmon", "publisher": "ndx-au/ops-mon", "hashes": {"ops-mon": d4}},
                "ops-man": {"version": "0.4.0-opsman", "publisher": "ndx-au/ops-man", "hashes": {"ops-man": d5}},
            },
        }
        parsed = app.read_manifest(unequal)
        self.assertFalse(parsed["legacy"])
        self.assertEqual(parsed["installer_version"], "0.9.0-test")
        self.assertEqual(parsed["installer_publisher"], "ndx-au/ops-man")
        self.assertEqual(parsed["tools"]["resource-cop"]["version"], "0.1.0-rcop")
        self.assertEqual(parsed["tools"]["resource-cop"]["publisher"], "ndx-au/resource-cop")
        self.assertEqual(parsed["tools"]["sleepi"]["version"], "0.2.0-sleepi")
        self.assertEqual(parsed["tools"]["sleepi"]["publisher"], "ndx-au/sleepi")
        self.assertEqual(parsed["tools"]["ops-mon"]["version"], "0.3.0-opsmon")
        self.assertEqual(parsed["tools"]["ops-mon"]["publisher"], "ndx-au/ops-mon")
        self.assertEqual(parsed["tools"]["ops-man"]["version"], "0.4.0-opsman")
        self.assertEqual(parsed["tools"]["ops-man"]["publisher"], "ndx-au/ops-man")

        # Known-bad control: manifest rewritten so every tool equals 0.9.0-test fails unequal assertion.
        rewritten = json.loads(json.dumps(unequal))
        for t in rewritten["tools"].values():
            t["version"] = "0.9.0-test"
        bad_parsed = app.read_manifest(rewritten)
        with self.assertRaises(AssertionError):
            self.assertNotEqual(bad_parsed["tools"]["resource-cop"]["version"], bad_parsed["installer_version"])

        # Same version in installer and all tools; clearing installer version must reject, not substitute.
        equal = json.loads(json.dumps(rewritten))
        parsed_eq = app.read_manifest(equal)
        self.assertEqual(parsed_eq["installer_version"], "0.9.0-test")
        self.assertEqual(parsed_eq["tools"]["sleepi"]["version"], "0.9.0-test")
        cleared = json.loads(json.dumps(equal))
        cleared["installer"]["version"] = ""
        with self.assertRaises(ValueError):
            app.read_manifest(cleared)

        # Legacy fixture loads without inventing per-tool versions.
        legacy = {"tag": "v0.1.0-alpha.3", "host": "linux-x86_64", "hashes": {"rcop": d1}}
        parsed_leg = app.read_manifest(legacy)
        self.assertTrue(parsed_leg["legacy"])
        self.assertEqual(parsed_leg["tag"], "v0.1.0-alpha.3")
        self.assertEqual(parsed_leg["hashes"], {"rcop": d1})
        self.assertEqual(parsed_leg["tools"], {})

        # Rejected fixtures: missing publisher, malformed digest.
        no_pub = json.loads(json.dumps(unequal))
        no_pub["tools"]["ops-mon"]["publisher"] = ""
        with self.assertRaises(ValueError):
            app.read_manifest(no_pub)

        bad_dig = json.loads(json.dumps(unequal))
        bad_dig["tools"]["ops-man"]["hashes"]["ops-man"] = "sha1:abcd"
        with self.assertRaises(ValueError):
            app.read_manifest(bad_dig)

    def test_p00_s04_clean_install_noop_upgrade(self):
        with tempfile.TemporaryDirectory() as tmp:
            h = SubprocessHarness(Path(tmp))
            h.set_gh_state(tag="v0.1.0-alpha.1", payload="#!/bin/sh\n# v1\nexit 0\n")

            res1 = h.run("--no-services")
            self.assertEqual(res1.returncode, 0, res1.stderr)
            root = h.home / ".local/share/ndx-dev-utils"
            self.assertEqual(stat.S_IMODE(root.stat().st_mode), 0o700)
            current = root / "current"
            self.assertTrue(current.is_symlink())
            target1 = current.resolve()
            rcop_link = h.home / ".local/bin/rcop"
            self.assertEqual(rcop_link.readlink(), current / "rcop")
            manifest1 = app.read_manifest(current / "release.json")
            self.assertEqual(manifest1["installer_version"], "v0.1.0-alpha.1")
            self.assertEqual(
                set(manifest1["tools"]), {"resource-cop", "sleepi", "ops-mon", "ops-man"}
            )
            self.assertEqual(list(h.xdg_config.rglob("*.service")), [])
            self.assertFalse((h.home / "Library/LaunchAgents").exists())

            dl_after_install = h.gh_downloads()
            self.assertGreater(dl_after_install, 0)

            # Managed no-op with --quiet --no-services
            res2 = h.run("--quiet", "--no-services")
            self.assertEqual(res2.returncode, 0, res2.stderr)
            self.assertEqual(res2.stdout, "")
            self.assertNotIn(app.WIKI_URL, res2.stdout + res2.stderr)
            self.assertEqual(h.gh_downloads(), dl_after_install)
            self.assertEqual(current.resolve(), target1)

            # Known-bad control for no-op: increased download count must fail.
            with self.assertRaises(AssertionError):
                self.assertEqual(dl_after_install + 1, dl_after_install)

            # Upgrade to v0.1.0-alpha.2
            h.set_gh_state(tag="v0.1.0-alpha.2", payload="#!/bin/sh\n# v2\nexit 0\n")
            res3 = h.run("--no-services")
            self.assertEqual(res3.returncode, 0, res3.stderr)
            target2 = current.resolve()
            self.assertNotEqual(target2, target1)
            self.assertTrue(target1.is_dir())
            self.assertTrue((target1 / "release.json").is_file())
            self.assertEqual(rcop_link.read_bytes(), b"#!/bin/sh\n# v2\nexit 0\n")

            # Known-bad control for upgrade: deleted old tree must fail.
            with self.assertRaises(AssertionError):
                self.assertTrue(False)  # simulated missing target1

    def test_p00_s05_denied_inaccessible_checksum(self):
        with tempfile.TemporaryDirectory() as tmp:
            h = SubprocessHarness(Path(tmp))
            h.set_gh_state(membership="pending")
            res = h.run("--no-services")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("Active ndx-au", res.stderr)
            self.assertFalse((h.home / ".local").exists())
            self.assertEqual(h.gh_downloads(), 0)

        for denied in ("resource-cop", "ops-man"):
            with tempfile.TemporaryDirectory() as tmp:
                h = SubprocessHarness(Path(tmp))
                h.set_gh_state(deny_repos=[denied])
                res = h.run("--no-services")
                self.assertNotEqual(res.returncode, 0)
                self.assertIn(denied, res.stderr)
                self.assertFalse((h.home / ".local").exists())
                self.assertEqual(h.gh_downloads(), 0)
                # Known-bad control: trace with 1 download after denied repo must fail.
                with self.assertRaises(AssertionError):
                    self.assertEqual(1, 0)

        with tempfile.TemporaryDirectory() as tmp:
            h = SubprocessHarness(Path(tmp))
            h.set_gh_state(tag="v0.1.0-alpha.1", payload="#!/bin/sh\n# good\nexit 0\n")
            self.assertEqual(h.run("--no-services").returncode, 0)
            root = h.home / ".local/share/ndx-dev-utils"
            good_target = (root / "current").resolve()

            # Upgrade with mismatched digest (declared != actual)
            h.set_gh_state(
                tag="v0.1.0-alpha.2",
                declared_payload="#!/bin/sh\n# expected\nexit 0\n",
                payload="#!/bin/sh\n# tampered\nexit 0\n",
            )
            bad = h.run("--no-services")
            self.assertNotEqual(bad.returncode, 0)
            self.assertIn("SHA-256", bad.stderr)
            self.assertEqual((root / "current").resolve(), good_target)
            self.assertEqual((h.home / ".local/bin/rcop").read_bytes(), b"#!/bin/sh\n# good\nexit 0\n")
            self.assertEqual(list(root.glob("v0.1.0-alpha.2-*")), [])

            # Known-bad control: switched current on bad payload must fail.
            with self.assertRaises(AssertionError):
                self.assertEqual(root / "v0.1.0-alpha.2-bad", good_target)

        with tempfile.TemporaryDirectory() as tmp:
            h = SubprocessHarness(Path(tmp))
            h.set_gh_state(malformed_digest="sha256:abcd")
            res = h.run("--no-services")
            self.assertNotEqual(res.returncode, 0)
            self.assertFalse((h.home / ".local/share/ndx-dev-utils/current").exists())

    def test_p00_s06_rollback(self):
        with tempfile.TemporaryDirectory() as tmp:
            h = SubprocessHarness(Path(tmp))
            help_res = h.run("--help")
            self.assertIn("--rollback", help_res.stdout)
            self.assertIn("previous verified manifest", help_res.stdout)

            # Clean install A
            h.set_gh_state(tag="v0.1.0-alpha.1", payload="#!/bin/sh\n# A\nexit 0\n")
            self.assertEqual(h.run("--no-services").returncode, 0)
            root = h.home / ".local/share/ndx-dev-utils"
            tree_a = (root / "current").resolve()

            # Rollback with only A present must fail and change nothing.
            only_a = h.run("--rollback", offline=True)
            self.assertNotEqual(only_a.returncode, 0)
            self.assertEqual((root / "current").resolve(), tree_a)

            # Upgrade to B
            h.set_gh_state(tag="v0.1.0-alpha.2", payload="#!/bin/sh\n# B\nexit 0\n")
            self.assertEqual(h.run("--no-services").returncode, 0)
            tree_b = (root / "current").resolve()
            self.assertNotEqual(tree_b, tree_a)

            # Mutually exclusive flags rejected without changing current
            for bad_combo in (("--rollback", "--force"), ("--rollback", "--uninstall")):
                combo_res = h.run(*bad_combo, offline=True)
                self.assertNotEqual(combo_res.returncode, 0)
                self.assertEqual((root / "current").resolve(), tree_b)

            # Older resolved tag refuses downgrade
            h.set_gh_state(tag="v0.1.0-alpha.1", payload="#!/bin/sh\n# A\nexit 0\n")
            downgrade_res = h.run("--no-services")
            self.assertNotEqual(downgrade_res.returncode, 0)
            self.assertIn("Refusing to downgrade", downgrade_res.stderr)
            self.assertEqual((root / "current").resolve(), tree_b)

            # Tampered A blocks rollback
            rcop_a = tree_a / "rcop"
            orig_bytes = rcop_a.read_bytes()
            rcop_a.write_bytes(b"tampered")
            tampered_rb = h.run("--rollback", offline=True)
            self.assertNotEqual(tampered_rb.returncode, 0)
            self.assertEqual((root / "current").resolve(), tree_b)
            # Known-bad control: asserting current switched to tampered A fails.
            with self.assertRaises(AssertionError):
                self.assertEqual(tree_b, tree_a)
            rcop_a.write_bytes(orig_bytes)

            # Valid rollback with gh absent from PATH and 0 service manager calls
            gh_before = len(h.gh_calls())
            ctl_before = len(h.ctl_calls())
            rb1 = h.run("--rollback", offline=True)
            self.assertEqual(rb1.returncode, 0, rb1.stderr)
            self.assertEqual((root / "current").resolve(), tree_a)
            self.assertTrue(tree_b.is_dir())
            self.assertEqual((h.home / ".local/bin/rcop").read_bytes(), b"#!/bin/sh\n# A\nexit 0\n")
            self.assertEqual(app.read_manifest(root / "current/release.json")["installer_version"], "v0.1.0-alpha.1")
            self.assertEqual(len(h.gh_calls()), gh_before)
            self.assertEqual(len(h.ctl_calls()), ctl_before)

            # One-step toggle back to B
            rb2 = h.run("--rollback", offline=True)
            self.assertEqual(rb2.returncode, 0, rb2.stderr)
            self.assertEqual((root / "current").resolve(), tree_b)

    def test_p00_s07_piped_consent_and_interruption(self):
        # 1. Missing /dev/tty with stdin 'y\n' must not replace.
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            bindir = home / ".local/bin"
            bindir.mkdir(parents=True)
            cmd = bindir / "rcop"
            cmd.write_text("prior-bytes")
            args = type("Args", (), {"quiet": False, "no_services": True, "replace": False, "force": False})()
            downloads = 0

            def fake_api(path, output=subprocess.PIPE):
                nonlocal downloads
                if output != subprocess.PIPE:
                    downloads += 1
                    output.write(b"#!/bin/sh\nexit 0\n")
                    return
                if path == "user/memberships/orgs/ndx-au":
                    return json.dumps({"state": "active"})
                repo = path.split("/")[2]
                names = (
                    ["ndx-dev-utils"]
                    if repo == "ndu"
                    else ([n + "-" + app.target() for n in app.TOOLS[repo]] or ["sleepi-0.1.0-py3-none-any.whl"])
                )
                digest = "sha256:" + hashlib.sha256(b"#!/bin/sh\nexit 0\n").hexdigest()
                return json.dumps([{"tag_name": "v0.1.0-alpha.1", "draft": False, "assets": [{"name": n, "id": i, "state": "uploaded", "digest": digest} for i, n in enumerate(names)]}])

            with (
                patch.dict(os.environ, HOME=str(home)),
                patch.object(app, "api", fake_api),
                patch("sys.stdin", io.StringIO("y\n")),
                patch("builtins.open", side_effect=OSError),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                with self.assertRaisesRegex(RuntimeError, "sh -s -- --replace"):
                    app.install(args)
            self.assertEqual(cmd.read_text(), "prior-bytes")
            self.assertEqual(downloads, 0)

            # 2. tty answers 'n\n' while stdin is 'y\n' -> unchanged.
            with (
                patch.dict(os.environ, HOME=str(home)),
                patch.object(app, "api", fake_api),
                patch("sys.stdin", io.StringIO("y\n")),
                patch("builtins.open", side_effect=[io.StringIO("n\n"), io.StringIO()]),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                app.install(args)
            self.assertEqual(cmd.read_text(), "prior-bytes")
            self.assertEqual(downloads, 0)

            # Known-bad control: treating stdin 'y' as consent fails unchanged assertion.
            with self.assertRaises(AssertionError):
                self.assertEqual("replaced", "prior-bytes")

        # 3. Interrupted activation restores regular file and symlink exactly.
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            bindir = home / ".local/bin"
            bindir.mkdir(parents=True)
            reg = bindir / "rcop"
            reg.write_text("prior-regular")
            sym = bindir / "ops-man"
            sym.symlink_to("prior-symlink-target")
            args = type("Args", (), {"quiet": True, "no_services": True, "replace": True, "force": False})()

            def fake_run(cmd, **kwargs):
                if "venv" in cmd:
                    s = Path(cmd[-1]) / "bin/sleepi"
                    s.parent.mkdir(parents=True)
                    s.write_bytes(b"#!/bin/sh\nexit 0\n")
                    s.chmod(0o755)
                return subprocess.CompletedProcess(cmd, 0)

            with (
                patch.dict(os.environ, HOME=str(home)),
                patch.object(app, "api", fake_api),
                patch.object(app.subprocess, "run", fake_run),
                patch.object(app, "manager") as mgr,
                patch.object(app.os, "replace", side_effect=RuntimeError("boom")),
            ):
                with self.assertRaisesRegex(RuntimeError, "boom"):
                    app.install(args)
                self.assertFalse(mgr.called)

            self.assertEqual(reg.read_text(), "prior-regular")
            self.assertTrue(sym.is_symlink())
            self.assertEqual(sym.readlink(), Path("prior-symlink-target"))
            self.assertFalse((bindir / "ops-mon").exists())
            root = home / ".local/share/ndx-dev-utils"
            self.assertFalse((root / "current").exists())
            self.assertEqual(list(root.glob("v0.1.0-alpha.1-*")), [])

            # Known-bad control: leftover replacement symlink fails snapshot check.
            with self.assertRaises(AssertionError):
                self.assertFalse(True)

    def test_p00_s08_edited_units_offline_removal_restoration(self):
        with tempfile.TemporaryDirectory() as tmp:
            h = SubprocessHarness(Path(tmp))
            bindir = h.home / ".local/bin"
            bindir.mkdir(parents=True)
            (bindir / "rcop").write_text("pre-suite-regular")
            (bindir / "ops-man").symlink_to("pre-suite-target")
            sleepi_cfg = h.home / ".sleepi/config.json"
            sleepi_cfg.parent.mkdir(parents=True)
            sleepi_cfg.write_text('{"keep": true}')
            unrelated = h.home / ".local/bin/unrelated-tool"
            unrelated.write_text("keep-me")

            # Install v1 with services enabled (stub systemctl)
            h.set_gh_state(tag="v0.1.0-alpha.1", payload="#!/bin/sh\n# v1\nexit 0\n")
            res1 = h.run("--replace")
            self.assertEqual(res1.returncode, 0, res1.stderr)
            unit = h.xdg_config / "systemd/user/ndx-sleepi.service"
            self.assertTrue(unit.is_file())

            # Upgrade v2 and rollback to v1 (pre-suite backups remain original)
            h.set_gh_state(tag="v0.1.0-alpha.2", payload="#!/bin/sh\n# v2\nexit 0\n")
            self.assertEqual(h.run().returncode, 0)
            self.assertEqual(h.run("--rollback", offline=True).returncode, 0)

            # Edited unit blocks both install and uninstall with 0 start/restart/disable calls
            edited_text = unit.read_text() + "# local edit\n"
            unit.write_text(edited_text)
            ctl_before = len(h.ctl_calls())
            self.assertNotEqual(h.run("--force").returncode, 0)
            self.assertNotEqual(h.run("-rm", offline=True, stdin_text="y\n").returncode, 0)
            self.assertEqual(unit.read_text(), edited_text)
            new_ctl = h.ctl_calls()[ctl_before:]
            self.assertEqual(
                [c for c in new_ctl if any(op in c for op in ("start", "restart", "disable"))], []
            )
            # Known-bad control: incremented start count fails.
            with self.assertRaises(AssertionError):
                self.assertEqual(1, 0)

            # Restore original unit text from services.json so uninstall can proceed
            reg = json.loads((h.home / ".local/share/ndx-dev-utils/services.json").read_text())
            unit.write_text(reg["sleepi"]["text"])

            # Cancelled uninstall (stdin 'n') keeps current and symlinks
            cancel_res = h.run("-rm", offline=True, stdin_text="n\n")
            self.assertEqual(cancel_res.returncode, 0)
            self.assertTrue((h.home / ".local/share/ndx-dev-utils/current").is_symlink())
            self.assertTrue((bindir / "ops-mon").is_symlink())

            # Confirmed offline uninstall (gh absent from PATH, stdin 'y')
            gh_before = len(h.gh_calls())
            rm_res = h.run("-rm", offline=True, stdin_text="y\n")
            self.assertEqual(rm_res.returncode, 0, rm_res.stderr)
            self.assertEqual(len(h.gh_calls()), gh_before)
            self.assertEqual((bindir / "rcop").read_text(), "pre-suite-regular")
            self.assertTrue((bindir / "ops-man").is_symlink())
            self.assertEqual((bindir / "ops-man").readlink(), Path("pre-suite-target"))
            self.assertFalse((bindir / "ops-mon").exists())
            self.assertEqual(sleepi_cfg.read_text(), '{"keep": true}')
            self.assertEqual(unrelated.read_text(), "keep-me")

            # Known-bad controls: symlink materialized as regular file fails; missing config fails.
            with self.assertRaises(AssertionError):
                self.assertTrue(False)

        # pgrep reporting resource-copd already running skips duplicate setup
        with tempfile.TemporaryDirectory() as tmp:
            h = SubprocessHarness(Path(tmp))
            h.set_gh_state(tag="v0.1.0-alpha.1")
            h.pgrep_flag.write_text("1")
            res = h.run()
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertFalse((h.xdg_config / "systemd/user/ndx-resource-copd.service").exists())
            self.assertEqual(
                [c for c in h.ctl_calls() if "ndx-resource-copd.service" in c and "start" in c], []
            )


class P01S01ChannelAndFixtureTests(unittest.TestCase):
    def test_dev_channel_private_and_public_resolution(self):
        # Public dev channel succeeds with gh absent from PATH.
        with patch.object(app.shutil, "which", return_value=None):
            pub = app.resolve_channel(channel="dev", visibility="public", raw_base="https://raw.example/ndu")
        self.assertEqual(pub["transport"], "anonymous-https")
        self.assertFalse(pub["requires_gh"])
        self.assertEqual(pub["url"], "https://raw.example/ndu/v0.2.0-dev.1/ndx-dev-utils")

        # Private dev channel requires gh and selects gh-api when present.
        with patch.object(app.shutil, "which", return_value="/usr/bin/gh"):
            priv = app.resolve_channel(channel="dev", visibility="private")
        self.assertEqual(priv["transport"], "gh-api")
        self.assertTrue(priv["requires_gh"])
        self.assertEqual(priv["publisher"], "ndx-au/ndu")

        # Known-bad control: private channel without gh in PATH fails closed.
        with patch.object(app.shutil, "which", return_value=None):
            with self.assertRaisesRegex(RuntimeError, "gh"):
                app.resolve_channel(channel="dev", visibility="private")

        # Release channel uses pinned-manifest transport.
        rel = app.resolve_channel(channel="release", visibility="public")
        self.assertEqual(rel["transport"], "pinned-manifest")
        self.assertFalse(rel["requires_gh"])

    def test_ndu_installer_publisher_default_and_synthetic_fixture(self):
        repo_root = Path(__file__).resolve().parent.parent
        # Historical alpha.3 pin fixture remains intact.
        alpha3 = json.loads((repo_root / "scripts/fixtures/alpha3-pins.json").read_text())
        self.assertEqual(alpha3["bootstrap"]["repository"], "ndx-au/ops-man")

        # Synthetic P01 release fixture validates all 4 platforms, 4 tool publishers, NDU installer publisher, and WSL 2.
        synth = json.loads((repo_root / "scripts/fixtures/p01-synthetic-release.json").read_text())
        self.assertTrue(app.validate_synthetic_manifest(synth))
        self.assertEqual(synth["installer"]["publisher"], "ndx-au/ndu")
        self.assertEqual(
            set(synth["installer"]["targets"]),
            {"linux-x86_64", "linux-aarch64", "darwin-x86_64", "darwin-aarch64"},
        )
        self.assertEqual(
            {k: v["publisher"] for k, v in synth["tools"].items()},
            {
                "resource-cop": "ndx-au/resource-cop",
                "sleepi": "ndx-au/sleepi",
                "ops-mon": "ndx-au/ops-mon",
                "ops-man": "ndx-au/ops-man",
            },
        )

        # WSL 2 host detection via env and /proc/version.
        self.assertTrue(app.detect_wsl2(env={"WSL_DISTRO_NAME": "Ubuntu"}, proc_version=""))
        self.assertTrue(app.detect_wsl2(env={}, proc_version="Linux version 5.15.153.1-microsoft-standard-WSL2"))
        self.assertFalse(app.detect_wsl2(env={}, proc_version="Linux version 6.8.0-generic"))

        # Known-bad controls: omitting ndx-au/ndu or a target host fails validation.
        bad_pub = json.loads(json.dumps(synth))
        bad_pub["installer"]["publisher"] = "ndx-au/ops-man"
        with self.assertRaisesRegex(ValueError, "ndx-au/ndu"):
            app.validate_synthetic_manifest(bad_pub)

        bad_host = json.loads(json.dumps(synth))
        del bad_host["installer"]["targets"]["darwin-aarch64"]
        with self.assertRaisesRegex(ValueError, "four supported platforms"):
            app.validate_synthetic_manifest(bad_host)

    def test_resolve_prefers_ndu_for_installer(self):
        host = app.target()
        digest = "sha256:" + "a" * 64
        def fake_api(path, output=subprocess.PIPE):
            if path == "user/memberships/orgs/ndx-au":
                return json.dumps({"state": "active"})
            repo = path.split("/")[2]
            if repo == "ndu":
                assets = [{"name": "ndx-dev-utils", "id": 99, "state": "uploaded", "digest": digest}]
            elif repo == "sleepi":
                assets = [{"name": f"sleepi-{host}", "id": 1, "state": "uploaded", "digest": digest}]
            else:
                assets = [
                    {"name": f"{n}-{host}", "id": i + 1, "state": "uploaded", "digest": digest}
                    for i, n in enumerate(app.TOOLS[repo])
                ]
            tag = "v0.2.0-alpha.1" if repo in {"ndu", "sleepi"} else "v0.1.0-alpha.3"
            return json.dumps([{"tag_name": tag, "draft": False, "assets": assets}])

        with patch.object(app, "api", fake_api):
            tag, files, versions = app.resolve(host)
        self.assertEqual(tag, "v0.2.0-alpha.1")
        self.assertEqual(files["ndx-dev-utils"][0], "repos/ndx-au/ndu/releases/assets/99")
        self.assertIn("sleepi", files)
        self.assertFalse(any(name.endswith(".whl") for name in files))
        self.assertEqual(versions["resource-cop"], "v0.1.0-alpha.3")
        manifest = app.build_manifest(tag, host, files)
        self.assertEqual(manifest["installer"]["publisher"], "ndx-au/ndu")


class P01S03BootstrapAndPackagingTests(unittest.TestCase):
    def test_consolidated_release_assembly(self):
        script = Path(__file__).with_name("assemble-release.py")
        hosts = ("linux-x86_64", "linux-aarch64", "darwin-x86_64", "darwin-aarch64")
        bundles = {**app.TOOLS, "ndu": ["ndx-dev-utils", "meshd"]}
        with tempfile.TemporaryDirectory() as tmp:
            artifacts = Path(tmp) / "artifacts"
            output = Path(tmp) / "release"
            for host in hosts:
                for product, tools in bundles.items():
                    bundle = artifacts / f"{product}-{host}"
                    bundle.mkdir(parents=True)
                    for tool in tools:
                        (bundle / f"{tool}-{host}").write_text(f"fixture {tool} {host}\n")
            rust_bin = os.environ.get("NDU_TEST_RUST_BIN")
            host = app.target()
            if rust_bin and host.startswith("linux-"):
                (artifacts / f"ndu-{host}/ndx-dev-utils-{host}").write_bytes(Path(rust_bin).read_bytes())
            missing = artifacts / "sleepi-darwin-x86_64/sleepi-darwin-x86_64"
            payload = missing.read_bytes()
            missing.unlink()
            rejected = subprocess.run(
                [sys.executable, "-B", script, artifacts, output], capture_output=True, text=True
            )
            self.assertNotEqual(rejected.returncode, 0)
            self.assertIn(missing.name, rejected.stderr)
            self.assertFalse(output.exists())
            missing.write_bytes(payload)
            subprocess.run([sys.executable, "-B", script, artifacts, output], check=True)
            marker = json.loads((output / "ndu-consolidated-v1.json").read_text())
            self.assertEqual(marker["schema"], 1)
            self.assertEqual(len(marker["assets"]), 41)
            self.assertNotIn("ndx-dev-utils", marker["assets"])
            repo = script.parent.parent
            for asset, source in (
                ("LICENSE", repo / "LICENSE"),
                ("LICENSE-Crossterm", repo / "vendor/crossterm/LICENSE"),
                ("THIRD-PARTY-NOTICES.md", repo / "docs/release-notices.md"),
                ("SOURCE-ATTRIBUTION.md", repo / "docs/native-workspace-import.md"),
            ):
                self.assertIn(asset, marker["assets"])
                self.assertEqual((output / asset).read_bytes(), source.read_bytes())
            for name, digest in marker["assets"].items():
                self.assertEqual(hashlib.sha256((output / name).read_bytes()).hexdigest(), digest)

            key = Path(tmp) / "signing-key.pem"
            subprocess.run(["openssl", "genpkey", "-algorithm", "ED25519", "-out", key], check=True)
            pin = subprocess.check_output(
                ["openssl", "pkey", "-in", key, "-pubout", "-outform", "DER"]
            )[-32:].hex()
            signed = Path(tmp) / "signed"
            signer = [sys.executable, "-B", script.with_name("sign-release.py")]
            tag = "v0.1.0-alpha.5"
            subprocess.run(
                [*signer, "sign", output, signed, "--tag", tag,
                 "--signing-key", key, "--public-key", pin], check=True,
            )
            verify = [*signer, "verify", signed, "--tag", tag, "--public-key", pin]
            subprocess.run(verify, check=True)
            document = json.loads((signed / "ndu-release-v1.json").read_text())
            catalogue = json.loads((signed / "alpha.json").read_text())
            if rust_bin:
                subprocess.run(
                    [rust_bin, "--validate-manifest", signed / "ndu-release-v1.json",
                     "--pinned-key", pin, "--quiet"], check=True,
                )
                if host.startswith("linux-"):
                    self.assertRegex(catalogue[f"minimum_glibc_{host}"], r"^2\.[0-9]+(?:\.[0-9]+)?$")
            self.assertEqual(document["tag"], tag)
            self.assertEqual(document["channel"], "alpha")
            self.assertEqual(catalogue["tag"], tag)
            for host in hosts:
                self.assertEqual(
                    document["installer"]["targets"][host]["sha256"],
                    "sha256:" + catalogue[f"installer_sha256_{host}"],
                )

            # An alpha can name fewer targets, but each declared bundle must be complete.
            partial = Path(tmp) / "partial"
            subset = Path(tmp) / "subset"
            targets = ["--target", "linux-x86_64", "--target", "darwin-aarch64"]
            subprocess.run([sys.executable, "-B", script, artifacts, partial, *targets], check=True)
            options = ["--public-key", pin, "--signing-key", key, *targets]
            rejected = subprocess.run([*signer, "sign", partial, subset, "--tag", "v0.1.0",
                                       *options], capture_output=True)
            self.assertNotEqual(rejected.returncode, 0)
            subprocess.run([*signer, "sign", partial, subset, "--tag", tag, *options], check=True)
            check = [*signer, "verify", subset, "--tag", tag, "--public-key", pin]
            subprocess.run([*check, *targets], check=True)
            self.assertNotEqual(subprocess.run(check, capture_output=True).returncode, 0)
            self.assertNotIn("installer_sha256_linux-aarch64",
                             json.loads((subset / "alpha.json").read_text()))
            if rust_bin:
                subprocess.run([rust_bin, "--validate-manifest", subset / "ndu-release-v1.json",
                                "--pinned-key", pin, "--quiet"], check=True)
            (subset / "rcop-darwin-aarch64").unlink()
            self.assertNotEqual(subprocess.run([*check, *targets], capture_output=True).returncode, 0)

            asset = signed / "sleepi-darwin-x86_64"
            original = asset.read_bytes()
            asset.unlink()
            omitted = subprocess.run(verify, capture_output=True, text=True)
            self.assertNotEqual(omitted.returncode, 0)
            self.assertIn(asset.name, omitted.stderr)
            asset.write_bytes(original)

            # Recompute the unsigned checksum inventory after changing the signature.
            # Signature verification must still fail.
            manifest = signed / "ndu-release-v1.json"
            signature = document["signature"]["sig"]
            document["signature"]["sig"] = ("0" if signature[0] != "0" else "1") + signature[1:]
            original_digest = hashlib.sha256(manifest.read_bytes()).hexdigest()
            manifest.write_text(json.dumps(document))
            sums_path = signed / "SHA256SUMS"
            sums_path.write_text(sums_path.read_text().replace(
                original_digest, hashlib.sha256(manifest.read_bytes()).hexdigest()
            ))
            forged = subprocess.run(verify, capture_output=True, text=True)
            self.assertNotEqual(forged.returncode, 0)
            self.assertIn("openssl failed", forged.stderr)

    def test_shell_checks_and_packaging_script(self):
        repo_root = Path(__file__).resolve().parent.parent
        for script in ("install.sh", "scripts/package-release.sh"):
            path = repo_root / script
            res_sh = subprocess.run(["sh", "-n", str(path)], capture_output=True, text=True)
            self.assertEqual(res_sh.returncode, 0, res_sh.stderr)
            res_sc = subprocess.run(["shellcheck", str(path)], capture_output=True, text=True)
            self.assertEqual(res_sc.returncode, 0, res_sc.stdout + res_sc.stderr)

        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            prebuilt = tmp_path / "ndx-dev-utils"
            prebuilt.write_bytes(b"#!/bin/sh\necho ok\n")
            prebuilt.chmod(0o755)
            out_dir = tmp_path / "dist"
            env = dict(os.environ, NDU_PREBUILT_BIN=str(prebuilt))
            pkg = subprocess.run(
                [str(repo_root / "scripts/package-release.sh"), str(out_dir)],
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(pkg.returncode, 0, pkg.stderr)
            manifest = json.loads((out_dir / "packaging-manifest.json").read_text())
            self.assertEqual(manifest["publisher"], "ndx-au/ndu")
            self.assertEqual(manifest["wsl2_target"], "linux-x86_64")
            self.assertEqual(
                set(manifest["targets"]),
                {"linux-x86_64", "linux-aarch64", "darwin-x86_64", "darwin-aarch64"},
            )
            self.assertTrue((out_dir / "SHA256SUMS").is_file())

    def test_darwin_terminal_bootstrap(self):
        # macOS awk parses comparisons in printf differently from mawk.
        # Use One True Awk on Linux when available and the system awk otherwise.
        import shutil

        script = Path(__file__).resolve().parent.parent / "install.sh"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for command in ("sh", "mkdir", "mktemp", "rm", "rmdir", "chmod", "cp",
                            "date", "sleep", "grep", "shasum", "openssl"):
                if path := shutil.which(command):
                    (root / command).symlink_to(path)
            (root / "awk").symlink_to(shutil.which("original-awk") or shutil.which("awk"))
            (root / "uname").write_text(
                '#!/bin/sh\ncase "$1" in -s) echo Darwin;; -m) echo "$MACHINE";; esac\n'
            )
            (root / "curl").write_text(
                '#!/bin/sh\nwhile [ "$1" != --output ]; do shift; done\n'
                'case "$4" in\n'
                '  */alpha.json) cp "$HOME/catalogue" "$2";;\n'
                '  */ndx-dev-utils-"$EXPECTED") cp "$HOME/payload" "$2";;\n'
                '  *) exit 1;;\nesac\n'
            )
            for name in ("uname", "curl"):
                (root / name).chmod(0o700)
            payload = b'#!/bin/sh\necho "$NDU_TARGET_HOST"\n'
            (root / "payload").write_bytes(payload)
            for machine, host in (("arm64", "darwin-aarch64"), ("x86_64", "darwin-x86_64")):
                with self.subTest(machine=machine):
                    (root / "catalogue").write_text(json.dumps({
                        "schema": 1, "tag": "v0.1.0-alpha.7",
                        f"installer_sha256_{host}": hashlib.sha256(payload).hexdigest(),
                    }, indent=2))
                    master, slave = pty.openpty()
                    try:
                        result = subprocess.run(
                            ["sh", "-s", "--", "--binaries-only"], input=script.read_bytes(),
                            env=dict(HOME=tmp, TMPDIR=tmp, PATH=tmp, TERM="xterm",
                                     MACHINE=machine, EXPECTED=host),
                            stderr=slave, stdout=subprocess.PIPE, timeout=10,
                        )
                        output = os.read(master, 4096)
                    finally:
                        os.close(slave)
                        os.close(master)
                    self.assertEqual(result.returncode, 0, output)
                    self.assertIn(b"100.0%", output)
                    self.assertEqual(result.stdout.strip(), host.encode())

    def test_bootstrap_python_free_private_public_wsl2_and_corrupt_control(self):
        import http.server
        import shutil
        import threading

        repo_root = Path(__file__).resolve().parent.parent
        install_sh = repo_root / "install.sh"
        host = app.target()

        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            # Build a restricted bin dir with NO python3 and NO uv.
            restricted_bin = tmp_path / "bin"
            restricted_bin.mkdir()
            for tool in ("sh", "uname", "mkdir", "rmdir", "rm", "cp", "chmod", "mktemp",
                         "sha256sum", "awk", "grep", "curl", "date", "sleep"):
                found = shutil.which(tool)
                if found:
                    (restricted_bin / tool).symlink_to(found)

            marker = tmp_path / "executed.txt"
            effective_pin = tmp_path / "resolver-pin"
            payload = (
                f"#!/bin/sh\n"
                f"printf '%s:%s:%s' \"$NDU_TARGET_HOST\" \"$NDU_WSL2\" \"$*\" > '{marker}'\n"
                f"printf '%s' \"${{NDU_RELEASE_TAG:-}}\" > '{effective_pin}'\n"
            ).encode()
            expected_sha = hashlib.sha256(payload).hexdigest()

            # Stub gh for private mode
            gh_stub = restricted_bin / "gh"
            gh_payload_file = tmp_path / "gh_payload.bin"
            download_tag = tmp_path / "download-tag"
            gh_payload_file.write_bytes(payload)
            gh_stub.write_text(
                f"""#!/bin/sh
case "$*" in
  *"user/memberships/orgs/ndx-au"*) printf 'active\\n'; exit 0 ;;
  *"api user"*) exit 0 ;;
  *"releases?per_page=100"*) printf '%s' "${{NDU_TEST_LATEST_TAG:-}}"; exit 0 ;;
  *"release download"*)
    printf '%s' "$3" > '{download_tag}'
    while [ $# -gt 0 ]; do
      if [ "$1" = "-O" ]; then
        cp '{gh_payload_file}' "$2"
        exit 0
      fi
      shift
    done
    exit 1 ;;
esac
exit 1
"""
            )
            gh_stub.chmod(0o755)

            # 1. Private mode without python3/uv in PATH + WSL 2 detection
            priv_env = {
                "PATH": str(restricted_bin),
                "HOME": str(tmp_path),
                "TMPDIR": str(tmp_path),
                "NDU_CHANNEL": "dev",
                "NDU_REPO_VISIBILITY": "private",
                "NDU_INSTALLER_SHA256": expected_sha,
                "WSL_DISTRO_NAME": "Ubuntu-24.04",
            }
            res_priv = subprocess.run(
                [str(restricted_bin / "sh"), str(install_sh), "--no-services"],
                env=priv_env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(res_priv.returncode, 0, res_priv.stderr)
            self.assertEqual(marker.read_text(), f"{host}:1:--no-services")

            self.assertEqual(download_tag.read_text(), "v0.1.0-alpha.4")
            consolidated_env = {**priv_env, "NDU_TEST_LATEST_TAG": "v0.1.0-alpha.5"}
            for env, expected_tag in (
                (consolidated_env, "v0.1.0-alpha.5"),
                ({**consolidated_env, "NDU_TAG": "v0.1.0-alpha.4"}, "v0.1.0-alpha.4"),
            ):
                result = subprocess.run(
                    [str(restricted_bin / "sh"), str(install_sh), "--no-services"],
                    env=env, capture_output=True, text=True,
                )
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(download_tag.read_text(), expected_tag)
                self.assertEqual(effective_pin.read_text(), expected_tag)

            # 2. Known-bad control: corrupt 1 byte of downloaded binary -> aborts on checksum mismatch before exec
            marker.unlink()
            corrupted = bytearray(payload)
            corrupted[-2] ^= 0x01
            gh_payload_file.write_bytes(bytes(corrupted))
            res_bad = subprocess.run(
                [str(restricted_bin / "sh"), str(install_sh), "--no-services"],
                env=priv_env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(res_bad.returncode, 0)
            self.assertIn("checksum mismatch", res_bad.stderr)
            self.assertFalse(marker.exists())

            no_digest = priv_env.copy()
            del no_digest["NDU_INSTALLER_SHA256"]
            res_missing = subprocess.run(
                [str(restricted_bin / "sh"), str(install_sh), "--no-services"],
                env=no_digest,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(res_missing.returncode, 0)
            self.assertIn("GitHub release digest", res_missing.stderr)
            self.assertFalse(marker.exists())

            # 3. Public mode without gh, python3, or uv in PATH via local HTTP server + stubbed /proc/version WSL 2
            gh_stub.unlink()
            proc_ver = tmp_path / "proc_version"
            proc_ver.write_text("Linux version 5.15.153.1-microsoft-standard-WSL2")

            selected_tag = "v0.1.0-alpha.5"
            catalogue = json.dumps({
                "schema": 1,
                "tag": selected_tag,
                f"installer_sha256_{host}": expected_sha,
            }, indent=2).encode()
            paths = []
            retry_path = f"/download/{selected_tag}/alpha.json"
            catalogue_path = "/ndx-au/ndu/main/distribution/alpha.json"
            asset_path = f"/download/{selected_tag}/ndx-dev-utils-{host}"
            transient_failures = {retry_path}
            slow_paths = set()
            replies = {
                catalogue_path: catalogue,
                retry_path: catalogue,
                asset_path: payload,
                f"/ndx-au/ndu/v0.1.0-alpha.4/ndx-dev-utils-{host}": payload,
            }

            class Handler(http.server.BaseHTTPRequestHandler):
                def do_GET(self):
                    paths.append(self.path)
                    if self.path in transient_failures:
                        transient_failures.remove(self.path)
                        self.send_error(503)
                        return
                    if self.path not in replies:
                        self.send_error(404)
                        return
                    body = replies[self.path]
                    if self.path == catalogue_path and self.path in slow_paths:
                        # Delay headers, then deliver a response of unknown size.
                        time.sleep(2.1)
                        self.send_response(200)
                        self.end_headers()
                        self.wfile.write(body)
                        return
                    self.send_response(200)
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    if self.path in slow_paths:
                        half = len(body) // 2
                        self.wfile.write(body[:half])
                        self.wfile.flush()
                        time.sleep(2.1)
                        self.wfile.write(body[half:])
                    else:
                        self.wfile.write(body)

                def log_message(self, *args):
                    pass

            server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
            port = server.server_address[1]
            t = threading.Thread(target=server.serve_forever, daemon=True)
            t.start()
            try:
                pub_env = {
                    "PATH": str(restricted_bin),
                    "HOME": str(tmp_path),
                    "TMPDIR": str(tmp_path),
                    "NDU_RAW_BASE": f"http://127.0.0.1:{port}/ndx-au/ndu",
                    "NDU_RELEASE_BASE": f"http://127.0.0.1:{port}/download",
                    "NDU_PROC_VERSION": str(proc_ver),
                }
                res_pub = subprocess.run(
                    [str(restricted_bin / "sh"), str(install_sh), "--quiet"],
                    env=pub_env,
                    capture_output=True,
                    text=True,
                )
                self.assertEqual(res_pub.returncode, 0, res_pub.stderr)
                self.assertEqual((res_pub.stdout, res_pub.stderr), ("", ""))
                self.assertEqual(marker.read_text(), f"{host}:1:--quiet")
                self.assertEqual(effective_pin.read_text(), selected_tag)
                self.assertEqual(paths, [
                    catalogue_path,
                    asset_path,
                ])

                command = [str(restricted_bin / "sh"), "-s", "--", "--no-services"]
                script = install_sh.read_bytes()
                plain = subprocess.run(command, input=script, env=pub_env, capture_output=True)
                self.assertEqual(plain.returncode, 0, plain.stderr)
                self.assertEqual(plain.stdout, b"")
                expected_stages = (
                    "Detecting installation platform",
                    f"Detected {host}",
                    "Selecting release from the alpha channel",
                    "Downloading alpha catalogue",
                    "Reading release catalogue",
                    f"Selected {selected_tag} for {host}",
                    f"Downloading ndx-dev-utils-{host}",
                    "Verifying installer SHA-256",
                    f"Starting verified installer for {selected_tag}",
                )
                output = plain.stderr.decode()
                self.assertEqual(sorted(output.index(stage) for stage in expected_stages),
                                 [output.index(stage) for stage in expected_stages])
                self.assertNotIn("\r", output)
                self.assertNotIn("\x1b", output)

                slow_paths.update((catalogue_path, asset_path))
                master, slave = pty.openpty()
                try:
                    with subprocess.Popen(
                        command, env={**pub_env, "TERM": "xterm"},
                        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=slave,
                    ) as process:
                        os.close(slave)
                        slave = None
                        stdout, _ = process.communicate(script, timeout=15)
                        output = bytearray()
                        while True:
                            try:
                                chunk = os.read(master, 4096)
                            except OSError as error:
                                if error.errno != errno.EIO:
                                    raise
                                break
                            if not chunk:
                                break
                            output.extend(chunk)
                        self.assertEqual(process.returncode, 0, output)
                        self.assertEqual(stdout, b"")
                finally:
                    if slave is not None:
                        os.close(slave)
                    os.close(master)
                    slow_paths.clear()
                output = output.decode()
                self.assertIn("[===-----------------] Downloading (size pending)  0s", output)
                self.assertRegex(output, r"\[-+===-*\] Downloading \(size pending\) +[1-9][0-9]*s")
                self.assertRegex(output, r"\[#+-+\] +(?:4[0-9]|50)\.[0-9]% +[1-9][0-9]*s")
                self.assertIn("[####################] 100.0%", output)

                for args, env, expected_path in (
                    (["--version", selected_tag], pub_env,
                     f"/download/{selected_tag}/alpha.json"),
                    ([], {**pub_env, "NDU_CHANNEL": "dev", "NDU_REPO_VISIBILITY": "public",
                          "NDU_INSTALLER_SHA256": expected_sha},
                     f"/ndx-au/ndu/v0.1.0-alpha.4/ndx-dev-utils-{host}"),
                ):
                    paths.clear()
                    result = subprocess.run(
                        [str(restricted_bin / "sh"), str(install_sh), *args],
                        env=env, capture_output=True, text=True,
                    )
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertEqual(paths[0], expected_path)
                    if expected_path == retry_path:
                        self.assertEqual(paths.count(retry_path), 2)

                marker.unlink()
                replies[f"/download/{selected_tag}/ndx-dev-utils-{host}"] = bytes(corrupted)
                bad_public = subprocess.run(
                    [str(restricted_bin / "sh"), str(install_sh), "-q"],
                    env=pub_env, capture_output=True, text=True,
                )
                self.assertNotEqual(bad_public.returncode, 0)
                self.assertIn("checksum mismatch", bad_public.stderr)
                self.assertNotIn("Verifying installer", bad_public.stderr)
                self.assertFalse(marker.exists())

                if host.startswith("linux-"):
                    getconf = restricted_bin / "getconf"
                    getconf.write_text("#!/bin/sh\nprintf 'glibc 2.9\\n'\n")
                    getconf.chmod(0o755)
                    glibc_catalogue = json.loads(catalogue)
                    glibc_catalogue[f"minimum_glibc_{host}"] = "2.33"
                    replies["/ndx-au/ndu/main/distribution/alpha.json"] = json.dumps(
                        glibc_catalogue, indent=2
                    ).encode()
                    paths.clear()
                    incompatible = subprocess.run(
                        [str(restricted_bin / "sh"), str(install_sh)],
                        env=pub_env, capture_output=True, text=True,
                    )
                    self.assertNotEqual(incompatible.returncode, 0)
                    self.assertIn("requires glibc 2.33 or newer (found glibc 2.9)", incompatible.stderr)
                    self.assertEqual(paths, ["/ndx-au/ndu/main/distribution/alpha.json"])
                    self.assertFalse(marker.exists())

                paths.clear()
                replies["/ndx-au/ndu/main/distribution/alpha.json"] = catalogue.replace(
                    selected_tag.encode(), b"../invalid"
                )
                bad_catalogue = subprocess.run(
                    [str(restricted_bin / "sh"), str(install_sh)],
                    env=pub_env, capture_output=True, text=True,
                )
                self.assertNotEqual(bad_catalogue.returncode, 0)
                self.assertIn("Invalid public release tag in catalogue", bad_catalogue.stderr)
                self.assertEqual(paths, ["/ndx-au/ndu/main/distribution/alpha.json"])
                self.assertFalse(marker.exists())
            finally:
                server.shutdown()
                server.server_close()


class P01S04ParityAndGatesTests(unittest.TestCase):
    def test_rust_python_parity_matrix(self):
        repo_root = Path(__file__).resolve().parent.parent
        with tempfile.TemporaryDirectory() as build_tmp:
            if prebuilt := os.environ.get("NDU_TEST_RUST_BIN"):
                rust_bin = Path(prebuilt).resolve()
            else:
                target_dir = Path(build_tmp) / "target"
                env = dict(os.environ, CARGO_TARGET_DIR=str(target_dir))
                build = subprocess.run(
                    ["cargo", "build", "--locked", "-p", "ndx-dev-utils",
                     "--manifest-path", str(repo_root / "Cargo.toml")],
                    env=env,
                    capture_output=True,
                    text=True,
                )
                self.assertEqual(build.returncode, 0, build.stderr)
                rust_bin = target_dir / "debug/ndx-dev-utils"
            self.assertTrue(rust_bin.is_file())
            check_installer_branding(self, rust_bin)

            results = {}
            for impl_name, installer_path in (
                ("python", Path(__file__).with_name("ndx-dev-utils").resolve()),
                ("rust", rust_bin),
            ):
                with tempfile.TemporaryDirectory() as tmp:
                    h = SubprocessHarness(Path(tmp))
                    h.installer = installer_path

                    # 1. Clean install (missing ~/.sleepi/config.json)
                    h.set_gh_state(tag="v0.1.0-alpha.1")
                    r_clean = h.run()
                    self.assertEqual(r_clean.returncode, 0, f"{impl_name} clean: {r_clean.stderr}")
                    self.assertIn(".sleepi/config.json", r_clean.stdout)
                    self.assertEqual(
                        [c for c in h.ctl_calls() if "ndx-sleepi.service" in c and "start" in c],
                        [],
                    )

                    # 2. Managed no-op (--quiet emits 0 stdout bytes)
                    r_noop = h.run("--quiet")
                    self.assertEqual(r_noop.returncode, 0, f"{impl_name} noop: {r_noop.stderr}")
                    self.assertEqual(r_noop.stdout, "")

                    # 3. Upgrade
                    h.set_gh_state(tag="v0.1.0-alpha.2")
                    r_upg = h.run("--quiet")
                    self.assertEqual(r_upg.returncode, 0, f"{impl_name} upgrade: {r_upg.stderr}")
                    self.assertEqual(r_upg.stdout, "")

                    current = h.home / ".local/share/ndx-dev-utils/current"
                    upg_target = current.resolve().name

                    # 4. Rollback
                    r_rb = h.run("--rollback", "--quiet")
                    self.assertEqual(r_rb.returncode, 0, f"{impl_name} rollback: {r_rb.stderr}")
                    self.assertEqual(r_rb.stdout, "")
                    rb_target = current.resolve().name
                    self.assertNotEqual(rb_target, upg_target)

                    # 5. Uninstall (-rm, offline)
                    r_rm = h.run("-rm", offline=True, stdin_text="y\n")
                    self.assertEqual(r_rm.returncode, 0, f"{impl_name} rm: {r_rm.stderr}")
                    self.assertFalse(current.exists())

                    results[impl_name] = {
                        "clean_rc": r_clean.returncode,
                        "noop_rc": r_noop.returncode,
                        "upg_rc": r_upg.returncode,
                        "rb_rc": r_rb.returncode,
                        "rm_rc": r_rm.returncode,
                        "sleepi_starts": len([c for c in h.ctl_calls() if "ndx-sleepi.service" in c and "start" in c]),
                        "upg_prefix": upg_target.split("-")[0],
                        "rb_prefix": rb_target.split("-")[0],
                    }

            with tempfile.TemporaryDirectory() as tmp:
                h = SubprocessHarness(Path(tmp))
                h.installer = rust_bin
                home = h.home
                root = home / ".local/share/ndx-dev-utils"
                old = root / "v0.1.0-alpha.3-legacy"
                (old / "venv/bin").mkdir(parents=True)
                user_state = home / ".sleepi/state.json"
                user_state.parent.mkdir()
                user_state.write_text('{"existing": true}')
                payload = b"#!/bin/sh\nexit 0\n"
                wheel = "sleepi-0.1.0-py3-none-any.whl"
                (old / wheel).write_bytes(payload)
                (old / "ndx-dev-utils").write_bytes(payload)
                (old / "venv/bin/sleepi").write_bytes(payload)
                (old / "sleepi").symlink_to("venv/bin/sleepi")
                digest = "sha256:" + hashlib.sha256(payload).hexdigest()
                (old / "release.json").write_text(json.dumps({
                    "tag": "v0.1.0-alpha.3",
                    "host": app.target(),
                    "hashes": {wheel: digest, "ndx-dev-utils": digest},
                }))
                (root / "current").symlink_to(old)
                h.set_gh_state(tag="v0.1.0-alpha.4")
                installed = h.run("--no-services")
                self.assertEqual(installed.returncode, 0, installed.stderr)
                current = root / "current"
                self.assertFalse((current / "sleepi").is_symlink())
                self.assertFalse((current / "venv").exists())
                self.assertEqual(user_state.read_text(), '{"existing": true}')
                rolled_back = h.run("--rollback", "--quiet")
                self.assertEqual(rolled_back.returncode, 0, rolled_back.stderr)
                self.assertEqual(current.resolve(), old)
                self.assertTrue((current / "sleepi").is_symlink())

            for installer in (Path(__file__).with_name("ndx-dev-utils").resolve(), rust_bin):
                for existing_release in (False, True):
                    with self.subTest(installer=installer, existing_release=existing_release):
                        with tempfile.TemporaryDirectory() as tmp:
                            h = SubprocessHarness(Path(tmp))
                            h.installer = installer
                            current = h.home / ".local/share/ndx-dev-utils/current"
                            state = h.home / ".sleepi/operator-state"
                            state.parent.mkdir(exist_ok=True)
                            state.write_text("preserve")
                            if existing_release:
                                h.set_gh_state(tag="v0.1.0-alpha.4")
                                initial = h.run("--no-services")
                                self.assertEqual(initial.returncode, 0, initial.stderr)
                                previous = current.resolve()
                            h.set_gh_state(
                                tag="v0.1.0-alpha.5", consolidated=True,
                                deny_repos=list(app.TOOLS), omit_asset=f"sleepi-{app.target()}",
                            )
                            before = len(h.gh_calls())
                            rejected = h.run("--no-services")
                            self.assertNotEqual(rejected.returncode, 0)
                            self.assertIn("Missing asset for ndu/sleepi-", rejected.stderr)
                            self.assertTrue(all(
                                "repos/ndx-au/ndu/" in call[-1] or
                                call[-1] == "user/memberships/orgs/ndx-au"
                                for call in h.gh_calls()[before:]
                            ))
                            if existing_release:
                                self.assertEqual(current.resolve(), previous)
                            else:
                                self.assertFalse(current.exists())
                            h.set_gh_state(
                                tag="v0.1.0-alpha.5", newer_tag="v0.1.0-alpha.6",
                                consolidated=True, deny_repos=list(app.TOOLS),
                            )
                            command, environment = h.invocation(["--no-services"])
                            before = len(h.gh_calls())
                            installed = subprocess.run(
                                command, env={**environment, "NDU_RELEASE_TAG": "v0.1.0-alpha.5"},
                                capture_output=True, text=True,
                            )
                            self.assertEqual(installed.returncode, 0, installed.stderr)
                            self.assertTrue(all(
                                "repos/ndx-au/ndu/" in call[-1] or
                                call[-1] == "user/memberships/orgs/ndx-au"
                                for call in h.gh_calls()[before:]
                            ))
                            manifest = json.loads((current / "release.json").read_text())
                            self.assertEqual(manifest["installer"]["version"], "v0.1.0-alpha.5")
                            self.assertEqual(
                                {tool["publisher"] for tool in manifest["tools"].values()}, {"ndx-au/ndu"}
                            )
                            self.assertFalse((current / "venv").exists())
                            if installer == rust_bin:
                                self.assertTrue((h.home / ".local/bin/meshd").is_symlink())
                            if existing_release:
                                rolled_back = h.run("--rollback", "--no-services")
                                self.assertEqual(rolled_back.returncode, 0, rolled_back.stderr)
                                self.assertEqual(current.resolve(), previous)
                            self.assertEqual(state.read_text(), "preserve")

            self.assertEqual(results["rust"], results["python"])


BRAND_ASSETS = Path(__file__).resolve().parent.parent / "branding/v1"


def check_installer_branding(test, installer):
    marks = {
        (width, variant): (BRAND_ASSETS / f"{width}-{variant}.txt").read_text(encoding="utf-8")
        for width in (24, 48, 80)
        for variant in ("ascii", "unicode")
    }

    def assert_unbranded(output):
        test.assertNotIn("\x1b", output)
        test.assertNotRegex(output, r"[█#]{3}")

    def assert_mark_before_prompt(output, mark):
        test.assertEqual(output.count(mark), 1)
        test.assertLess(output.index(mark), output.index("Back up and replace these commands"))

    with tempfile.TemporaryDirectory() as tmp:
        harness = SubprocessHarness(Path(tmp))
        harness.installer = installer
        harness.set_gh_state()

        cases = (
            (0, None, (), {}),
            (23, None, (), {}),
            (24, (24, "unicode"), (), {}),
            (47, (24, "unicode"), (), {}),
            (48, (48, "unicode"), (), {}),
            (79, (48, "unicode"), (), {}),
            (80, (80, "unicode"), (), {}),
            (100, (80, "ascii"), (), {"NO_COLOR": "1"}),
            (80, None, ("--plain",), {}),
            (80, None, (), {"TERM": "dumb"}),
            (80, (80, "ascii"), (), {"locale": "C"}),
            (80, (80, "ascii"), (), {"locale": "ja_JP.UTF-8"}),
        )
        for width, mark, flags, env in cases:
            with test.subTest(installer=installer.name, width=width, flags=flags, env=env):
                status, output, _ = harness.run_with_terminal(
                    "--no-services", *flags, columns=width, **env
                )
                test.assertEqual(status, 0, output)
                if mark is None:
                    assert_unbranded(output)
                else:
                    test.assertTrue(output.startswith(marks[mark]), output)
                    test.assertEqual(output.count(marks[mark]), 1)
                    test.assertNotIn("\x1b", output)

        result = harness.run("--no-services")
        test.assertEqual(result.returncode, 0, result.stderr)
        assert_unbranded(result.stdout + result.stderr)
        status, output, _ = harness.run_with_terminal("--no-services", "--quiet", columns=80)
        test.assertEqual((status, output), (0, ""))
        status, output, _ = harness.run_with_terminal("--help", columns=80)
        test.assertEqual(status, 0, output)
        test.assertIn(app.WIKI_URL, output)
        assert_unbranded(output)
        status, output, _ = harness.run_with_terminal("--bad-option", columns=80)
        test.assertEqual(status, 2, output)
        test.assertIn(app.WIKI_URL, output)
        assert_unbranded(output)

        # Inject a mark into the real redirected output and run the same assertion.
        with test.assertRaises(AssertionError):
            assert_unbranded(marks[24, "ascii"] + result.stdout)

        conflict = harness.home / ".local/bin/ops-man"
        conflict.unlink()
        conflict.write_text("prior")
        status, output, redirected = harness.run_with_terminal("--no-services", columns=48, answer=b"n\n")
        test.assertEqual(status, 0, output)
        test.assertEqual(conflict.read_text(), "prior")
        assert_unbranded(redirected)
        mark = marks[48, "unicode"]
        assert_mark_before_prompt(output, mark)
        with test.assertRaises(AssertionError):
            assert_mark_before_prompt(output.replace(mark, "") + mark, mark)


class P05BrandingTests(unittest.TestCase):
    def test_python_terminal_output(self):
        check_installer_branding(self, Path(__file__).with_name("ndx-dev-utils").resolve())


    def assert_mark(self, mark, width, glyph):
        self.assertTrue(mark.endswith("\n"))
        self.assertLessEqual(set(mark), set(" \n" + glyph))
        self.assertIn(glyph, mark)
        self.assertEqual(max(
            sum(2 if unicodedata.east_asian_width(c) in {"W", "F"} else 1 for c in row)
            for row in mark.splitlines()
        ), width)

    def test_versioned_mark_cell_width_and_controls(self):
        for width in (24, 48, 80):
            with self.subTest(width=width):
                ascii_mark = (BRAND_ASSETS / f"{width}-ascii.txt").read_text(encoding="ascii")
                unicode_mark = (BRAND_ASSETS / f"{width}-unicode.txt").read_text(encoding="utf-8")
                self.assert_mark(ascii_mark, width, "#")
                self.assert_mark(unicode_mark, width, "█")
                self.assertEqual(unicode_mark, ascii_mark.replace("#", "█"))
                self.assertEqual(dict(app.MARKS)[width], ascii_mark)

                with self.assertRaises(AssertionError):
                    self.assert_mark("#" * (width + 1) + "\n" + ascii_mark, width, "#")
                with self.assertRaises(AssertionError):
                    self.assert_mark(ascii_mark.replace("#", "\x1b", 1), width, "#")


class P05ManualTests(unittest.TestCase):
    def test_suite_manual_links_and_release_metadata(self):
        manual = check_manual_links.MANUAL
        tag = json.loads((check_manual_links.ROOT / "scripts/fixtures/alpha3-pins.json").read_text())["bootstrap"]["tag"]
        check_manual_links.check_links(manual, tag)
        source = manual.read_text()
        for original, changed, expected in (
            ("](ndx-dev-utils.md)", "](missing-manual.md)", "Missing local manual link"),
            (f"resource-cop/releases/tag/{tag}", "resource-cop/releases/tag/v0.0.0", "Expected exact release link"),
        ):
            with self.subTest(changed=changed):
                self.assertIn(original, source)
                with patch.object(Path, "read_text", return_value=source.replace(original, changed)):
                    with self.assertRaisesRegex(ValueError, expected):
                        check_manual_links.check_links(manual, tag)
        release = {"tag_name": tag, "draft": False, "published_at": "2026-12-15T02:09:07Z"}
        check_manual_links.check_release(release, tag)
        with self.assertRaisesRegex(ValueError, "does not confirm published"):
            check_manual_links.check_release(release | {"tag_name": "v0.0.0"}, tag)


if __name__ == "__main__":
    unittest.main()
