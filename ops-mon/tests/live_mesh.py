"""Qualify installed Ops Mon and meshd binaries over private Linux Unix IPC."""

import argparse
from contextlib import ExitStack
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pty
import re
import select
import signal
import socket
import struct
import subprocess
import tempfile
import termios
import time
import uuid


def eventually(check, seconds, message):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if check():
            return
        time.sleep(0.03)
    raise AssertionError(message)


def sock_count(process):
    return sum(
        os.readlink(fd).startswith("socket:")
        for fd in Path(f"/proc/{process.pid}/fd").iterdir()
    )


def finish(process):
    if process.poll() is None:
        process.kill()
    process.wait(timeout=2)


class Viewer:
    def __init__(self, cleanup, binary, env, profile, mesh=True):
        self.master, self.slave = pty.openpty()
        cleanup.callback(os.close, self.slave)
        cleanup.callback(self.close_master)
        fcntl.ioctl(
            self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", 35, 140, 0, 0)
        )
        self.original_termios = termios.tcgetattr(self.slave)
        args = [binary, "--config", profile]
        if mesh:
            args.append("--mesh")
        self.process = subprocess.Popen(
            args, stdin=self.slave, stdout=self.slave, stderr=self.slave,
            start_new_session=True, env=env,
        )
        cleanup.callback(finish, self.process)
        self.output = bytearray()

    def contains(self, *markers):
        assert self.process.poll() is None, self.output[-300:]
        if select.select([self.master], [], [], 0.05)[0]:
            self.output.extend(os.read(self.master, 65536))
            self.output = self.output[-262144:]
        return all(
            marker in self.output if isinstance(marker, bytes) else marker.search(self.output)
            for marker in markers
        )

    def close_master(self):
        if self.master is not None:
            os.close(self.master)
            self.master = None

    def exit(self, mode):
        start = time.monotonic()
        if mode == "quit":
            os.write(self.master, b"q")
        elif mode == "hangup":
            self.close_master()
        else:
            termios.tcflow(self.slave, termios.TCOOFF)
            os.write(self.master, b"?")
            time.sleep(0.05)
            self.process.send_signal(signal.SIGTERM)
        self.process.wait(timeout=2)
        if mode != "hangup":
            termios.tcflow(self.slave, termios.TCOON)
            assert termios.tcgetattr(self.slave) == self.original_termios
        if mode == "quit":
            assert self.process.returncode == 0
        assert not Path(f"/proc/{self.process.pid}/task").exists()
        return round((time.monotonic() - start) * 1000)


def publisher(path, cpu):
    path.write_text(json.dumps({
        "age_ms": 2500, "cpu_percent": cpu, "memory_available_bytes": 536870912,
    }))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ops_mon", type=lambda path: Path(path).resolve(strict=True))
    parser.add_argument("meshd", type=lambda path: Path(path).resolve(strict=True))
    parser.add_argument("--keep-subscriber", action="store_true", help="negative cleanup control")
    options = parser.parse_args()

    with tempfile.TemporaryDirectory(prefix="om-live-") as temp, ExitStack() as cleanup:
        root = Path(temp)
        env = dict(os.environ, XDG_RUNTIME_DIR=str(root), TERM="xterm-256color")
        env.pop("OPS_MON_MESH_FIXTURE", None)
        env.pop("OPS_MON_MESH_STATE_DIR", None)
        fixtures = root / "fixtures"
        fixtures.mkdir()
        provider = fixtures / "ops-mon.json"
        publisher(provider, 71.24)
        endpoint = root / "ndu/meshd.sock"

        def daemon():
            process = subprocess.Popen(
                [options.meshd, "run", "--fixture-dir", fixtures,
                 "--fixture-interval-ms", "1000"],
                env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
            )
            cleanup.callback(finish, process)
            eventually(endpoint.is_socket, 2, "meshd observer socket missing")
            return process

        profiles = {}
        for mode in ["grid", "slideshow"]:
            profile = root / f"{mode}.json"
            profile.write_text(json.dumps({
                "version": 1, "mode": mode,
                "hosts": [{"id": "test-host", "label": "Test Host", "local": True}],
            }))
            profiles[mode] = profile

        # Start the opted-in viewer while the daemon is unavailable.
        grid = Viewer(cleanup, options.ops_mon, env, profiles["grid"])
        eventually(lambda: grid.contains(b"MESH UNAVAILABLE"), 2, "offline viewer did not draw")
        first = daemon()
        eventually(lambda: grid.contains(b"71.24%", b"512MiB", b"OK 2s"), 4,
                   "grid did not receive the real, age-bearing daemon summary")
        idle = sock_count(first)
        default = Viewer(cleanup, options.ops_mon, env, profiles["grid"], mesh=False)
        eventually(lambda: default.contains(b"Test Host"), 2, "default viewer did not draw")
        assert sock_count(first) == idle, "default viewer connected to meshd"
        task_names = [
            task.read_text().strip()
            for task in Path(f"/proc/{default.process.pid}/task").glob("*/comm")
        ]
        assert "mesh-observer" not in task_names, task_names
        assert b"71.24%" not in default.output
        default.exit("quit")

        slide = Viewer(cleanup, options.ops_mon, env, profiles["slideshow"])
        eventually(lambda: slide.contains(b"Test Host"), 2, "slideshow did not draw")
        # Next host selects the discovered mesh peer.
        eventually(lambda: sock_count(first) == idle + 1, 4, "second viewer never subscribed")
        time.sleep(0.3)
        os.write(slide.master, b"l")
        eventually(lambda: slide.contains(b"71.24%", b"512MiB"), 4,
                   "slideshow did not receive the shared daemon summary")
        os.write(slide.master, b" ")
        descriptors = sock_count(first)
        viewer_descriptors = sock_count(grid.process)

        # Drop the daemon to force both viewers to subscribe on a new connection.
        finish(first)
        publisher(provider, 83.56)
        # The renderer may keep the decimal point and update digits with
        # a terminal cursor move between the integer and fractional parts.
        recovered_cpu = re.compile(rb"83(?:\.|\x1b\[\d+;\d+H)56")
        updated_cpu = re.compile(rb"64(?:\.|\x1b\[\d+;\d+H)97")
        restarted = daemon()  # pin safely recovers the abandoned socket
        eventually(lambda: grid.contains(recovered_cpu), 6, "grid reconnect did not recover")
        # The old installation can remain visible until expiry. Select the peer
        # carrying the replacement value by moving through all visible hosts.
        for _ in range(3):
            if slide.contains(recovered_cpu):
                break
            os.write(slide.master, b"l")
            time.sleep(0.25)
        eventually(lambda: slide.contains(recovered_cpu), 4, "slideshow reconnect did not recover")
        assert sock_count(restarted) == descriptors
        assert sock_count(grid.process) == viewer_descriptors

        # The second viewer keeps the single daemon alive after the first closes.
        term_ms = grid.exit("stalled-term")
        eventually(lambda: sock_count(restarted) == descriptors - 1, 2,
                   "stopped viewer leaked its observer socket")
        publisher(provider, 64.97)
        eventually(lambda: slide.contains(updated_cpu), 4, "remaining viewer lost the feed")
        if options.keep_subscriber:
            leak = cleanup.enter_context(socket.socket(socket.AF_UNIX, socket.SOCK_STREAM))
            leak.connect(str(endpoint))
            leak.sendall((json.dumps({
                "version": 1, "op": "subscribe", "client": str(uuid.uuid4()),
                "capabilities": ["ops-mon.sample"],
            }) + "\n").encode())
            leak.settimeout(2)
            assert b"subscribed" in leak.recv(4096)

        quit_ms = slide.exit("quit")
        try:
            assert restarted.wait(timeout=3) == 0
        except subprocess.TimeoutExpired as error:
            raise AssertionError("last viewer left a live sampling lease") from error
        assert not endpoint.exists()

        # Abrupt PTY loss while a real live observer is connected.
        third = daemon()
        hangup = Viewer(cleanup, options.ops_mon, env, profiles["grid"])
        eventually(lambda: hangup.contains(b"64.97%"), 4, "hangup viewer never received data")
        hangup_ms = hangup.exit("hangup")
        assert third.wait(timeout=3) == 0
        assert not endpoint.exists()

        print(json.dumps({
            "ops_mon_sha256": hashlib.sha256(options.ops_mon.read_bytes()).hexdigest(),
            "meshd_sha256": hashlib.sha256(options.meshd.read_bytes()).hexdigest(),
            "scope": "Linux local Unix IPC with one daemon and a controlled Ops Mon publisher",
            "viewer_shutdown_ms": {"paused_term": term_ms, "quit": quit_ms, "hangup": hangup_ms},
            "daemon_socket_count_two_viewers": descriptors,
            "viewer_socket_count": viewer_descriptors,
        }, sort_keys=True))


if __name__ == "__main__":
    main()
