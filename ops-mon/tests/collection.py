"""Linux PTY transport checks. Run with Python 3, pyte, cc and a built ops-mon path."""
import fcntl
import json
import os
from pathlib import Path
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time


def fake_ssh():
    alias = sys.argv[-2]
    count = Path(alias)
    n = int(count.read_text()) + 1 if count.exists() else 1
    count.write_text(str(n))
    with open("calls", "a") as log:
        print(json.dumps([time.monotonic(), os.getpid(), n, sys.argv[1:], sys.stdin.read()]), file=log)
    if alias.startswith("stall"):
        time.sleep(10)
    if alias == "closed":
        os.close(1)
        time.sleep(10)
    if alias == "fail":
        sys.exit(1)
    if alias == "bad" or alias == "cycle" and n in (2, 3):
        print("bad")
        return
    fields = [
        f"cpu {n} 0 0 {n} 0 0 0 0",
        "MemTotal: 100 kB\nMemAvailable: 25 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB",
        "", "", "0", str(n), f"eth0: {n} 0 0 0 0 0 0 0 0", "boot",
        "dev 10 4 6 40% /\ndev 20 5 15 25% /work",
    ]
    reply = "\0".join(fields) + "\0"
    if alias in ("large", "limit"):
        reply = reply.replace("boot", "boot" + "x" * (262144 - len(reply) + (alias == "large")))
    sys.stdout.write(reply)


class Dashboard:
    def __init__(self, binary, root, hosts, *, env=None, **options):
        import pyte

        self.root = root
        self.log = root / "calls"
        profile = dict(version=1, glyphs="ascii", refreshSeconds=1, staleSeconds=2,
                       parallelism=2, timeoutSeconds=1, hosts=hosts)
        profile.update(options)
        (root / "profile").write_text(json.dumps(profile))
        self.master, self.slave = pty.openpty()
        self.original = termios.tcgetattr(self.slave)
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        self.screen = pyte.Screen(80, 24)
        self.stream = pyte.ByteStream(self.screen)
        def setup_ctty():
            os.setsid()
            fcntl.ioctl(self.slave, termios.TIOCSCTTY, 0)

        self.process = subprocess.Popen(
            [binary, "--config", "profile"], cwd=root, stdin=self.slave, stdout=self.slave,
            stderr=self.slave, env=dict(os.environ, PATH=str(root), NO_COLOR="1", **(env or {})),
            preexec_fn=setup_ctty,
        )

    def calls(self):
        return [json.loads(line) for line in self.log.read_text().splitlines()] if self.log.exists() else []

    def wait(self, pattern, timeout=0.8):
        until = time.monotonic() + timeout
        while time.monotonic() < until:
            if re.search(pattern, "\n".join(self.screen.display)):
                return
            if select.select([self.master], [], [], 0.02)[0]:
                self.stream.feed(os.read(self.master, 65536))
        raise AssertionError((pattern, self.screen.display))

    def close(self, interrupt=False):
        try:
            if interrupt:
                self.process.send_signal(signal.SIGINT)
            else:
                os.write(self.master, b"q")
            assert self.process.wait(0.8) == 0
            assert termios.tcgetattr(self.slave) == self.original
            for _, pid, *_ in self.calls():
                assert not Path(f"/proc/{pid}").exists(), pid
        finally:
            self.process.kill()
            self.process.wait()
            os.close(self.master)
            os.close(self.slave)


def host(alias, mount="/", interface="eth0"):
    return dict(id=alias, ssh=alias, mount=mount, interface=interface)


def install(root):
    program = root / "ssh"
    program.write_text("#!" + sys.executable + "\n" + Path(__file__).read_text())
    program.chmod(0o700)


def transport(binary):
    queries = set()
    for alias in ("missing", "ok", "limit", "large", "bad", "fail", "stall", "closed"):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            if alias != "missing":
                install(root)
            node = host(alias, "/work", "eth1") if alias == "ok" else host(alias, "/absent")
            ui = Dashboard(binary, root, [node])
            try:
                if alias in ("ok", "limit"):
                    ui.wait(r"OK 0s")
                    ui.wait(r"cpu\s+\?")
                    ui.wait(r"swap\s+off")
                    ui.wait(r"/work\s+25.0%" if alias == "ok" else r"/absent\s+--")
                    ui.wait(r"cpu\s+50.00%", 1.5)
                else:
                    ui.wait("OFFLINE", 1.4 if alias in ("stall", "closed") else 0.8)
                for _, _, _, args, stdin in ui.calls():
                    assert args[-2] == alias and stdin == ""
                    assert {"-T", "-n", "-a", "-x", "-oBatchMode=yes", "-oStrictHostKeyChecking=yes",
                            "-oUpdateHostKeys=no", "-oClearAllForwardings=yes"}.issubset(args)
                    queries.add(args[-1])
                print(alias, len(ui.calls()))
            finally:
                ui.close()
    assert len(queries) == 1, "query varied with profile"


def slow_mount(binary):
    # Restrict the simulated filesystem stall to this disposable process tree.
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        install(root)
        for path, value in (("/", r"[0-9.]+%"), ("/missing-volume", "--")):
            ui = Dashboard(binary, root, [dict(id="local", local=True, mount=path)])
            try:
                ui.wait("OK 0s")
                ui.wait(path + r"\s+" + value)
            finally:
                ui.close()
        shim = root / "slow.so"
        subprocess.run(["cc", "-shared", "-fPIC", "-x", "c", "-", "-o", shim], check=True,
                       text=True, input=r"""
#include <stdio.h>
#include <unistd.h>
#include <sys/statvfs.h>
int statvfs(const char *path, struct statvfs *out) {
    FILE *log = fopen("probes", "a");
    fprintf(log, "%d\n", getpid());
    fclose(log);
    sleep(5);
    return -1;
}
""")
        hosts = [dict(id="A", local=True), dict(id="B", local=True), host("good")]
        for delay, interrupt in ((0.3, True), (0.3, False), (1.7, False)):
            (root / "probes").write_text("")
            ui = Dashboard(binary, root, hosts, env={"LD_PRELOAD": str(shim)})
            try:
                ui.wait("WAIT")
                time.sleep(delay)
                pids = (root / "probes").read_text().split()
                assert len(pids) == 2, pids
                if delay > 1:
                    assert ui.calls(), "blocked disk checks starved healthy peer"
                    ui.wait(r"/\s+--")
            finally:
                ui.close(interrupt=interrupt)
            for pid in pids:
                assert not Path(f"/proc/{pid}").exists(), pid
        print("local disk probes timed out and cancelled cleanly")


def scheduling(binary):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        install(root)
        aliases = ["cycle", "stall", "bad", "ok", "fail"]
        ui = Dashboard(binary, root, list(map(host, aliases)))
        try:
            ui.wait(r"OK 0s")
            ui.wait(r"FAILED [01]s", 1.6)
            ui.wait(r"STALE 2s", 1.6)
            ui.wait(r"BACK 0s", 1.6)
            ui.wait(r"cpu\s+50.00%")
            times = {name: [t for t, _, _, args, _ in ui.calls() if args[-2] == name]
                     for name in aliases}
            print({name: len(starts) for name, starts in times.items()})
            assert all(len(starts) >= 2 for starts in times.values())
            # A 1 s timeout must finish before another call to the same host.
            assert times["stall"][1] - times["stall"][0] >= 1.8
        finally:
            ui.close()
    for interrupt in (True, False):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            install(root)
            ui = Dashboard(binary, root, list(map(host, ["stall", "ok", "stall2", "bad"])),
                           timeoutSeconds=3, staleSeconds=5, footer=False)
            try:
                ui.wait("WAIT")
                until = time.monotonic() + 0.8
                while len(ui.calls()) < 3 and time.monotonic() < until:
                    time.sleep(0.02)
                invoked = sorted(row[3][-2] for row in ui.calls())
                assert invoked == ["ok", "stall", "stall2"], invoked
                os.write(ui.master, b"f")
                ui.wait("q quit", 0.3)
                print("healthy poll during stall, both slots occupied, footer responds")
            finally:
                ui.close(interrupt)


def paused_slideshow(binary):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        install(root)
        names = ["ok", "cycle", "fail"]
        ui = Dashboard(binary, root, list(map(host, names)), mode="slideshow", slideSeconds=2)
        try:
            ui.wait("SLIDE 1/3")
            os.write(ui.master, b" l")
            ui.wait("PAUSED 2/3")
            ui.wait("FAILED", 1.8)
            ui.wait("STALE 2s", 1.5)
            ui.wait("BACK 0s", 1.5)
            assert "PAUSED 2/3" in ui.screen.display[0]
            for name in names:
                assert sum(args[-2] == name for _, _, _, args, _ in ui.calls()) >= 3
            os.write(ui.master, b"l")
            ui.wait("PAUSED 3/3")
            ui.wait("OFFLINE")
            os.write(ui.master, b"l")
            ui.wait("PAUSED 1/3")
            ui.wait(r"cpu\s+50.00%")
            print("hidden hosts sampled during pause, selected host recovered")
        finally:
            ui.close()


if __name__ == "__main__":
    if Path(sys.argv[0]).name == "ssh":
        fake_ssh()
    else:
        transport(Path(sys.argv[1]).resolve())
        scheduling(Path(sys.argv[1]).resolve())
        slow_mount(Path(sys.argv[1]).resolve())
        paused_slideshow(Path(sys.argv[1]).resolve())
