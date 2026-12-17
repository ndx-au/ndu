"""Run the real Rust binary under a Linux PTY. Use only synthetic sources."""

import argparse
from contextlib import contextmanager
import os
from pathlib import Path
import pty
import re
import select
import shutil
import signal
import subprocess
import tempfile
import termios
import time

import pyte

ROOT = Path(__file__).resolve().parents[1]
ESC = b"\x1b"
ENTER = b"\r"


class Session:
    def __init__(self, master, process, cols, lines):
        self.master = master
        self.process = process
        self.screen = pyte.Screen(cols, lines)
        self.stream = pyte.ByteStream(self.screen)
        self.raw = bytearray()

    def resize(self, cols, lines):
        self.screen.resize(lines=lines, columns=cols)
        termios.tcsetwinsize(self.master, (lines, cols))
        self.process.send_signal(signal.SIGWINCH)

    def send(self, data):
        os.write(self.master, data)

    def drain(self, timeout):
        if select.select([self.master], [], [], timeout)[0]:
            data = os.read(self.master, 65536)
            self.raw.extend(data)
            self.stream.feed(data)
            return True
        return False

    def wait(self, *patterns, keys=b"", timeout=3):
        if keys:
            self.send(keys)
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            self.drain(0.04)
            display = "\n".join(line.rstrip() for line in self.screen.display)
            if all(p in display for p in patterns):
                return display
        raise AssertionError(f"Missing {patterns!r}\n{display}")

    def quit(self, keys=b"q", code=0):
        if keys:
            self.send(keys)
        deadline = time.monotonic() + 3
        while self.process.poll() is None and time.monotonic() < deadline:
            self.drain(0.05)
        while self.drain(0):
            pass
        assert self.process.wait(timeout=1) == code, "wrong exit code"
        assert b"\x1b[?1049l" in self.raw and b"\x1b[?25h" in self.raw, "missing terminal cleanup"


@contextmanager
def terminal(binary, size=(80, 24), fixture="demo", flags=(), **env):
    master, slave = pty.openpty()
    try:
        original = termios.tcgetattr(slave)
        termios.tcsetwinsize(slave, size[::-1])
        process = subprocess.Popen(
            [binary, "tui", *(["--fixture", fixture] if fixture else []), *flags],
            stdin=slave, stdout=slave, stderr=slave, start_new_session=True,
            env={**os.environ, "TERM": "xterm-256color", **env},
        )
        try:
            yield Session(master, process, *size)
            assert process.poll() is not None, "did not quit"
            assert original == termios.tcgetattr(slave), "termios not restored"
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
    finally:
        os.close(master)
        os.close(slave)


def journey(binary, size, captures, **env):
    with terminal(binary, size, **env) as tty:
        overview = tty.wait("[1 Overview]", "indexer", "[REPLAY]", "[READ-ONLY]", "Resource Cop", "Sleepi", "[FRESH]", "Inspect workload")
        tty.wait("[2 Resources]", "3.0 GiB", "FILESYSTEMS", keys=b"\t\x1b[C\r")
        tty.wait("[3 Services]", "cache", keys=b"3")
        tty.wait("No matches", keys=b"/qqq")
        tty.wait("cache", keys=ESC)
        tty.wait("> indexer", "Filter / wait", keys=b"/wait\r")
        tty.wait("SERVICES / INSPECT", "Waiting for build capacity", "indexer", keys=ENTER)
        tty.wait("> indexer", "SERVICE ", keys=ESC)
        tty.wait("cache", "> indexer", keys=ESC)
        tty.wait("SORTED", "> indexer", keys=b"s")
        tty.wait("#2", "> indexer", keys=b"r")
        detail = tty.wait("SERVICES / INSPECT", "ID          indexer", "Waiting for build capacity", "disabled", keys=ENTER)
        tty.wait("HELP / Services", keys=b"?")
        tty.wait("SERVICES / INSPECT", keys=ESC)
        tty.wait("[4 Workloads]", "> compile", keys=b"4")
        tty.wait("> link", keys=ESC+b"[B")
        tty.wait("> compile", keys=ESC+b"[A")
        tty.wait("[5 Events]", "indexer", keys=b"5")
        tty.wait("[6 Diagnostics]", "Last good", keys=b"6")
        tty.resize(64, 15)
        tty.wait("local / Diagnostics", "Last good")
        tty.resize(*size)
        tty.wait("[6 Diagnostics]")
        tty.quit()
        if captures:
            for name, screen in [("overview", overview), ("detail", detail)]:
                (captures / f"{name}-{size[0]}x{size[1]}.txt").write_text(screen.rstrip()+"\n")


def narrow(binary, **env):
    with terminal(binary, (30, 10), **env) as tty:
        tty.wait("Provider health", "h hints q quit", "ops-man status", "--json", timeout=1)
        tty.quit()


def interrupted(binary, **env):
    with terminal(binary, fixture="partial", flags=["--ascii", "--no-color"], **env) as tty:
        tty.wait("[UNAVAILABLE]", "[PARTIAL]", "indexer")
        tty.process.send_signal(signal.SIGINT)
        tty.quit(b"")
        assert tty.raw.isascii()
        assert not re.search(rb"\x1b\[[0-9;]*(?:38|48);", tty.raw)


def normal(binary, captures):
    for size in ((80, 24), (120, 40)):
        journey(binary, size, captures)
    narrow(binary)
    interrupted(binary)
    with terminal(binary, fixture="sleepi-stale", NO_COLOR="1") as tty:
        tty.wait("[STALE]")
        tty.quit(b"\x03")
        assert b"38;2;" not in tty.raw
    with terminal(binary, fixture="none") as tty:
        tty.wait("[UNAVAILABLE]", "N/A")
        tty.quit()
    print("PASS navigation, inspection, reorder, refresh, resize, outage, stale, ASCII, no color and restoration")



def challenge(binary, **env):
    with terminal(binary, OM_SAMPLES="yes", **env) as tty:
        tty.wait("indexer")
        display = tty.wait("工具", "safe?", keys=b"3")
        assert b"\x1b[31mINJECT" not in tty.raw, "control leaked"
        assert "工具" in display and "[AWAKE]" in display
        tty.wait("> indexer", keys=ESC+b"[B")
        tty.wait("SERVICES / INSPECT", keys=ENTER)
        tty.wait("#2", "indexer left this list. Selection cleared.", keys=b"r")
        tty.wait("#3", "[UNAVAILABLE]", keys=b"r")
        tty.wait("#4", "[FRESH]", "indexer", keys=b"r")
        tty.quit()


def inject(root, path, needle, replacement):
    file = root / "src" / "tui" / path
    text = file.read_text()
    if text.count(needle) != 1:
        raise RuntimeError("Update control for " + needle)
    file.write_text(text.replace(needle, replacement))


def controls():
    # Keep all deliberate defects and extra synthetic inputs out of production.
    with tempfile.TemporaryDirectory() as tmp:
        workspace_manifest = subprocess.check_output(
            ["cargo", "locate-project", "--workspace", "--message-format", "plain"],
            cwd=ROOT, text=True, timeout=5,
        ).strip()
        workspace = Path(workspace_manifest).parent
        staged = Path(tmp) / "workspace"
        # Preserve the shared lock, path patches and local tracked-source edits.
        # Exclude job artifacts and untracked files from the disposable copy.
        tracked = subprocess.check_output(["git", "ls-files", "-z"], cwd=workspace)
        for raw_path in tracked.split(b"\0"):
            if not raw_path:
                continue
            relative = Path(os.fsdecode(raw_path))
            source = workspace / relative
            if source.is_symlink() or source.is_file():
                destination = staged / relative
                destination.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(source, destination, follow_symlinks=False)
        root = staged / ROOT.relative_to(workspace)
        inject(root, "mod.rs", "self.report = report;", r'''
            let mut report = report;
            if std::env::var_os("OM_SAMPLES").is_some() {
                match self.count {
                    1 => {
                        report.data["services"][0]["id"] = serde_json::json!("工具");
                        report.data["services"][0]["reason"] = serde_json::json!("safe\x1b[31mINJECT");
                    }
                    2 => { report.data["services"].as_array_mut().unwrap().remove(1); }
                    3 => {
                        report.sources.get_mut("sleepi").unwrap().state = State::Unavailable;
                        report.data["services"]=Value::Null;
                    }
                    _ => {}
                }
            }
            self.report = report;
        ''')
        inject(root, "mod.rs", "self.sorted = !self.sorted,", '''
            {
                let before = self.index(&self.filtered());
                self.sorted = !self.sorted;
                if std::env::var_os("OM_INDEX").is_some() {
                    self.selected = before.map(|n|identity(self.filtered()[n]));
                }
            },''')
        inject(root, "mod.rs", "let _ = disable_raw_mode();", '''
            if std::env::var_os("OM_RAW").is_none(){let _ = disable_raw_mode();}''')
        inject(root, "mod.rs", "let _restore = Restore;", '''
            let _restore = Restore;
            if std::env::var_os("OM_ERROR").is_some() {
                execute!(stdout(), EnterAlternateScreen)?;
                return Err(io::Error::other("injected draw error"));
            }''')
        inject(root, "render.rs", '"1-6 view h hints q quit"',
               'if std::env::var_os("OM_NARROW").is_some() {""} else {"1-6 view h hints q quit"}')
        inject(root, "render.rs", "if c.is_control()",
               'if c.is_control() && std::env::var_os("OM_LEAK").is_none()')
        target = root / "target"
        subprocess.run(["cargo", "build", "--quiet", "--locked", "--offline",
                        "-j", "2", "--target-dir", target], cwd=root, check=True)
        binary = target / "debug" / "ops-man"
        normal(binary, None)
        challenge(binary)
        with terminal(binary, OM_ERROR="1") as tty:
            tty.quit(b"", code=1)
            assert b"injected draw error" in tty.raw
        print("PASS Unicode, hostile labels, disappearance, recovery and handled error")
        for setting, operation, failure in [
            ("OM_INDEX", lambda **kw: journey(binary, (80,24), None, **kw), "> indexer"),
            ("OM_RAW", lambda **kw: interrupted(binary, **kw), "termios not restored"),
            ("OM_NARROW", lambda **kw: narrow(binary, **kw), "h hints q quit"),
            ("OM_LEAK", lambda **kw: challenge(binary, **kw), "safe?"),
        ]:
            try:
                operation(**{setting:"1"})
            except AssertionError as exc:
                if failure not in str(exc):
                    raise
                print("REJECTED", setting, str(exc).splitlines()[0])
            else:
                raise AssertionError(f"Control {setting} passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--captures", type=Path)
    parser.add_argument("--controls", action="store_true")
    args = parser.parse_args()
    normal(args.binary.resolve(), args.captures)
    if args.controls:
        controls()
