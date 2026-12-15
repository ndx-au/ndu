"""Exercise the installer without GitHub access or a real home directory."""

import hashlib
import importlib.machinery
import importlib.util
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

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
        names = [n if n == "ndx-dev-utils" else n + "-" + app.target() for n in app.TOOLS[repo]] or [
            "sleepi-0.1.0-py3-none-any.whl"
        ]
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


if __name__ == "__main__":
    unittest.main()
