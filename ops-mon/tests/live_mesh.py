"""Qualify installed Ops Mon and meshd binaries over private Linux Unix IPC."""

import argparse
from contextlib import ExitStack
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pty
import select
import shutil
import signal
import socket
import struct
import subprocess
import tempfile
import termios
import time
import uuid

import pyte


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
    def __init__(self, cleanup, binary, env, profile=None, flags=()):
        self.master, self.slave = pty.openpty()
        cleanup.callback(os.close, self.slave)
        cleanup.callback(self.close_master)
        fcntl.ioctl(
            self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", 35, 140, 0, 0)
        )
        self.original_termios = termios.tcgetattr(self.slave)
        args = [binary, *flags]
        if profile:
            args.extend(["--config", profile])
        self.process = subprocess.Popen(
            args, stdin=self.slave, stdout=self.slave, stderr=self.slave,
            start_new_session=True, env=env,
        )
        cleanup.callback(finish, self.process)
        self.screen = pyte.Screen(140, 35)
        self.stream = pyte.ByteStream(self.screen)

    def contains(self, *markers):
        assert self.process.poll() is None, self.screen.display
        if select.select([self.master], [], [], 0.05)[0]:
            self.stream.feed(os.read(self.master, 65536))
        return all(marker in "\n".join(self.screen.display) for marker in markers)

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


LOCAL = "11111111-1111-4111-8111-111111111111"
REMOTE = "22222222-2222-4222-8222-222222222222"


def send_summary(stream, peer, seq, *, cpu=None, age=0):
    provider = {"age_ms": age}
    if cpu is not None:
        provider.update(cpu_percent=cpu, memory_available_bytes=536870912)
    stream.sendall((json.dumps({
        "version": 1, "peer": peer, "session": peer, "seq": seq,
        "providers": {"ops-mon": provider},
    }) + "\n").encode())


def accept_viewer(cleanup, listener):
    stream, _ = listener.accept()
    cleanup.callback(stream.close)
    with stream.makefile("r") as incoming:
        sub = json.loads(incoming.readline())
    assert sub["capabilities"] == ["ops-mon.sample"]
    stream.sendall((json.dumps({
        "op": "subscribed", "client": sub["client"], "decision": "accept",
        "reason": None, "results": {"ops-mon.sample": "supported"},
    }) + "\n").encode())
    return stream


def automatic(cleanup, binary, env, root, endpoint):
    # A sibling stub records an automatic launch without opening any network sockets.
    installed = root / "bin"
    installed.mkdir()
    monitor = installed / "ops-mon"
    shutil.copy2(binary, monitor)
    sibling = installed / "meshd"
    sibling.write_text('#!/bin/sh\nprintf "%s\n" "$*" > "$XDG_RUNTIME_DIR/launch"\n')
    sibling.chmod(0o700)
    launch = root / "launch"

    profile = root / "disabled.json"
    profile.write_text(json.dumps({
        "version": 1, "mesh": False, "hosts": [{"id": "local", "local": True}],
    }))
    endpoint.parent.mkdir(mode=0o700)
    listener = cleanup.enter_context(socket.socket(socket.AF_UNIX, socket.SOCK_STREAM))
    listener.bind(str(endpoint))
    endpoint.chmod(0o600)
    listener.listen()
    listener.settimeout(3)

    marker = Path(env["XDG_CONFIG_HOME"]) / "ndu/mesh-disabled"
    marker.parent.mkdir(parents=True)
    for overrides, flags, cfg in [
        ({}, ("--standalone",), None),
        ({"NDU_MESH_DISABLED": "1"}, ("--mesh",), None),
        ({}, (), profile),
    ]:
        disabled = Viewer(cleanup, monitor, dict(env, **overrides), cfg, flags)
        eventually(lambda: disabled.contains("local"), 2, "opted-out viewer did not draw")
        disabled.exit("quit")
    marker.touch()
    disabled = Viewer(cleanup, monitor, env)
    eventually(lambda: disabled.contains("Standalone"), 2, "marker did not suppress mesh")
    disabled.exit("quit")
    marker.unlink()
    assert not select.select([listener], [], [], 0)[0], "opted-out viewer contacted meshd"

    viewer = Viewer(cleanup, monitor, env)
    stream = accept_viewer(cleanup, listener)
    send_summary(stream, LOCAL, 1, cpu=93.17)
    send_summary(stream, REMOTE, 1)
    eventually(lambda: viewer.contains("Waiting for live peers"), 2, "local fallback missing")
    assert not viewer.contains("GRID") and not viewer.contains("93.17%")
    assert not launch.exists(), "viewer spawned a broker despite an existing socket"
    send_summary(stream, REMOTE, 2, cpu=71.24)
    eventually(lambda: viewer.contains("GRID 1/2", "71.24%", "512MiB"), 3,
               "a reporting peer did not open the fleet")
    send_summary(stream, REMOTE, 2, cpu=99.99)  # duplicated sequence must be ignored
    time.sleep(0.15)
    viewer.contains()
    assert not viewer.contains("99.99%")
    os.write(viewer.master, b"d")
    eventually(lambda: viewer.contains("LOCAL", "Mesh live"), 2, "manual diagnostics failed")
    os.write(viewer.master, b"g")
    eventually(lambda: viewer.contains("GRID", "71.24%"), 2, "manual grid failed")
    os.write(viewer.master, b"a")
    eventually(lambda: not viewer.contains("a auto"), 2, "automatic mode did not resume")

    # Disconnection returns locally, and the next subscription establishes its
    # own local identity before delivering remote telemetry.
    stream.close()
    stream = accept_viewer(cleanup, listener)
    eventually(lambda: viewer.contains("LOCAL", "Mesh unavailable"), 2, "disconnect fallback missing")
    send_summary(stream, LOCAL, 8, cpu=93.17)
    send_summary(stream, REMOTE, 3, cpu=83.56)
    eventually(lambda: viewer.contains("GRID", "83.56%"), 3, "fleet did not recover")

    send_summary(stream, REMOTE, 4, cpu=83.56, age=16_000)
    eventually(lambda: viewer.contains("LOCAL", "Waiting for live peers"), 2, "stale peer kept fleet open")
    viewer.exit("quit")
    stream.close()
    listener.close()
    endpoint.unlink()

    viewer = Viewer(cleanup, monitor, env)
    eventually(launch.is_file, 3, "viewer did not start a sibling broker")
    assert launch.read_text() == "run --auto\n"
    eventually(lambda: viewer.contains("Mesh unavailable"), 2, "unavailable fallback missing")
    return viewer.exit("quit")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ops_mon", type=lambda path: Path(path).resolve(strict=True))
    parser.add_argument("meshd", type=lambda path: Path(path).resolve(strict=True))
    parser.add_argument("--keep-subscriber", action="store_true", help="negative cleanup control")
    options = parser.parse_args()

    with tempfile.TemporaryDirectory(prefix="om-live-") as temp, ExitStack() as cleanup:
        root = Path(temp)
        env = dict(os.environ, XDG_RUNTIME_DIR=str(root), TERM="xterm-256color",
                   XDG_CONFIG_HOME=str(root / "config"))
        for key in ["OPS_MON_MESH_FIXTURE", "OPS_MON_MESH_STATE_DIR", "NDU_MESH_DISABLED"]:
            env.pop(key, None)
        endpoint = root / "ndu/meshd.sock"
        auto_quit_ms = automatic(cleanup, options.ops_mon, env, root, endpoint)
        fixtures = root / "fixtures"
        fixtures.mkdir()
        publisher(fixtures / "ops-mon.json", 71.24)

        def daemon():
            process = subprocess.Popen(
                [options.meshd, "run", "--fixture-dir", fixtures,
                 "--fixture-interval-ms", "1000"], env=env, stdout=subprocess.DEVNULL,
                 stderr=subprocess.PIPE,
            )
            cleanup.callback(finish, process)
            eventually(endpoint.is_socket, 2, "meshd observer socket missing")
            return process

        broker = daemon()
        first = Viewer(cleanup, options.ops_mon, env, flags=("--mesh",))
        eventually(lambda: first.contains("Waiting for live peers"), 2, "first viewer never subscribed")
        descriptors = sock_count(broker)
        second = Viewer(cleanup, options.ops_mon, env)
        eventually(lambda: second.contains("Waiting for live peers"), 2, "second viewer never subscribed")
        eventually(lambda: sock_count(broker) == descriptors + 1, 2, "viewers did not share the broker")
        assert not first.contains("71.24%") and not second.contains("71.24%")
        term_ms = first.exit("stalled-term")
        eventually(lambda: sock_count(broker) == descriptors, 2, "stopped viewer leaked its observer")
        if options.keep_subscriber:
            leak = cleanup.enter_context(socket.socket(socket.AF_UNIX, socket.SOCK_STREAM))
            leak.connect(str(endpoint))
            leak.sendall((json.dumps({
                "version": 1, "op": "subscribe", "client": str(uuid.uuid4()),
                "capabilities": ["ops-mon.sample"],
            }) + "\n").encode())
            leak.settimeout(2)
            assert b"subscribed" in leak.recv(4096)
        quit_ms = second.exit("quit")
        try:
            assert broker.wait(timeout=3) == 0
        except subprocess.TimeoutExpired as error:
            raise AssertionError("last viewer left a live sampling lease") from error
        assert not endpoint.exists()

        third = daemon()
        hangup = Viewer(cleanup, options.ops_mon, env)
        eventually(lambda: hangup.contains("Waiting for live peers"), 2, "hangup viewer never subscribed")
        hangup_ms = hangup.exit("hangup")
        assert third.wait(timeout=3) == 0
        assert not endpoint.exists()
        print(json.dumps({
            "ops_mon_sha256": hashlib.sha256(options.ops_mon.read_bytes()).hexdigest(),
            "meshd_sha256": hashlib.sha256(options.meshd.read_bytes()).hexdigest(),
            "scope": "Linux private Unix IPC with synthetic remote telemetry and a separate real meshd fixture",
            "viewer_shutdown_ms": {"paused_term": term_ms, "quit": quit_ms,
                                   "hangup": hangup_ms, "automatic": auto_quit_ms},
            "daemon_socket_count_two_viewers": descriptors + 1,
        }, sort_keys=True))


if __name__ == "__main__":
    main()
