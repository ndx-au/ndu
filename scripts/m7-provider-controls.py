#!/usr/bin/env python3
"""Qualify signed offline packages in a disposable Linux network namespace."""

from collections import defaultdict
from contextlib import ExitStack, contextmanager
import fcntl
import http.server
import json
import os
from pathlib import Path
import pty
import re
import select
import shlex
import signal
import socket
import struct
import subprocess
import sys
import termios
import threading
import time
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "protocol"))
from packaged_fleet import line, server, wait_for


FIELDS = {
    "ops-mon": {"age_ms", "cpu_percent", "memory_available_bytes"},
    "sleepi": {"age_ms", "awake", "asleep"},
    "resource-cop": {"age_ms", "pressure"},
}


def check_projection(frame):
    assert set(frame) == {"version", "peer", "session", "seq", "providers"}, frame
    for name, entry in frame["providers"].items():
        assert set(entry) <= FIELDS[name], (name, entry)


def reject(check, *args):
    try:
        check(*args)
    except AssertionError:
        return
    raise AssertionError(f"Known-bad control passed {check.__name__}")


def check_latest(pending, current, reference):
    assert current > pending + 2, (pending, current, reference)
    assert current + 1 >= reference, (pending, current, reference)


def check_reaped(pid):
    assert not Path(f"/proc/{pid}").exists(), pid


def check_sample(data):
    assert isinstance(data.get("cpu_percent"), (int, float)), data
    assert data["memory_available_bytes"] > 0, data


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=4)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=4)
            raise


def screen(transcript):
    """Recover text cells from cursor-addressed ASCII terminal output."""
    rows = [[" "] * 140 for _ in range(32)]
    row = col = 0
    for part in re.split(rb"(\x1b\[[0-?]*[ -/]*[@-~])", transcript):
        if part.startswith(b"\x1b["):
            if part.endswith(b"H"):
                coordinates = (part[2:-1] or b"1;1").split(b";")
                if len(coordinates) == 2:
                    row, col = (int(value or 1) - 1 for value in coordinates)
            elif part == b"\x1b[2J":
                rows = [[" "] * 140 for _ in range(32)]
            continue
        for char in part.decode("ascii", errors="ignore"):
            if char == "\r":
                col = 0
            elif char == "\n":
                row += 1
            elif char >= " " and row < len(rows) and col < len(rows[row]):
                rows[row][col] = char
                col += 1
    return "\n".join("".join(row) for row in rows).encode()


class Trial:
    def __init__(self, root, stack):
        self.root = root
        self.stack = stack
        self.log = stack.enter_context((root / "providers.log").open("wb"))
        self.trace = root / "cpu-windows.log"
        self.cpu_probe = root / "cpu-probe.so"

    def binary(self, node, name):
        return self.root / f"h{node}/.local/bin" / name

    def env(self, node):
        home = self.root / f"h{node}"
        return dict(HOME=str(home), XDG_RUNTIME_DIR=str(self.root / f"r{node}"),
                    PATH=f"{home}/.local/bin:/usr/bin:/bin", XDG_CONFIG_HOME=str(home / ".config"),
                    TMPDIR=str(self.root), TMP=str(self.root), TEMP=str(self.root), TERM="xterm-256color")

    def start(self, node, name, *args, trace=False):
        env = self.env(node)
        if trace:
            env.update(LD_PRELOAD=str(self.cpu_probe), NDU_TEST_CPU_TRACE=str(self.trace))
        process = subprocess.Popen([self.binary(node, name), *args], env=env,
                                   stdout=self.log, stderr=self.log)
        self.stack.callback(stop, process)
        return process

    def command(self, node, name, *args, check=True):
        return subprocess.run([self.binary(node, name), *args], env=self.env(node), timeout=10,
                              capture_output=True, check=check)

    def result(self, node, name, *args, check=True):
        return json.loads(self.command(node, name, *args, check=check).stdout)

    def check_local_sample(self):
        assert not self.socket("a").exists()
        sample = self.command("a", "ops-mon", "--sample", check=False)
        assert sample.returncode == 0, sample.stderr
        check_sample(json.loads(sample.stdout))
        assert not self.socket("a").exists()

    def socket(self, node):
        return self.root / f"r{node}/ndu/meshd.sock"

    def reader(self, node, *, slow=False, stack=None):
        stack = self.stack if stack is None else stack
        conn = stack.enter_context(socket.socket(socket.AF_UNIX))
        conn.connect(str(self.socket(node)))
        conn.settimeout(12)
        conn.sendall(line(dict(version=1, op="subscribe", client=str(uuid.uuid4()),
                               capabilities=["ops-man.inspect"])))
        stream = stack.enter_context(conn.makefile("rb", buffering=0 if slow else -1))
        assert json.loads(stream.readline())["op"] == "subscribed"
        return stream

    @staticmethod
    def observe(stream, predicate, timeout=20):
        end = time.monotonic() + timeout
        frame = None
        while time.monotonic() < end:
            frame = json.loads(stream.readline())
            check_projection(frame)
            if predicate(frame):
                return frame
        raise AssertionError(f"expected observation missing, last frame={frame}")

    def cpu_window(self, observed, record, started=0):
        reads = defaultdict(list)
        for row in self.trace.read_text().splitlines():
            instant, pid, _, *values = row.split()
            reads[int(pid)].append((float(instant), list(map(int, values[:8]))))
        captured = observed - record["age_ms"] / 1000
        recent = [
            (pid, points) for pid, points in reads.items()
            if len(points) == 3 and 0 <= captured - points[-1][0] <= 0.35
        ]
        assert len(recent) == 1, [(p, [t for t, _ in s]) for p, s in reads.items()]
        pid, points = recent[0]
        (start, before), (end, after) = points[-2:]
        if start < started:
            return False
        ticks = [right - left for left, right in zip(before, after)]
        cpu = 100 * (sum(ticks) - ticks[3] - ticks[4]) / sum(ticks)
        assert 0.17 <= end - start <= 0.5, points
        assert abs(record["cpu_percent"] - cpu) <= 3, (record, cpu, points)
        mem = next(row for row in Path("/proc/meminfo").read_text().splitlines()
                   if row.startswith("MemAvailable:"))
        available = int(mem.split()[1]) * 1024
        assert abs(record["memory_available_bytes"] - available) <= 192 * 1024**2, (record, available)
        print(json.dumps(dict(pid=pid, window_ms=round((end-start)*1000),
                              cpu_observed=record["cpu_percent"], cpu_independent=round(cpu, 2),
                              memory_observed=record["memory_available_bytes"],
                              memory_independent=available, source_age_ms=record["age_ms"])), flush=True)
        return True

    def tty(self, node, name, *args):
        master, slave = pty.openpty()
        self.stack.callback(os.close, master)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 32, 140, 0, 0))
        try:
            child = subprocess.Popen([self.binary(node, name), *args], env=self.env(node),
                                     stdin=slave, stdout=slave, stderr=slave, start_new_session=True)
        finally:
            os.close(slave)
        self.stack.callback(stop, child)
        return master, child

    def rendered(self, master, name, *markers):
        path = self.root / f"{name}.pty"
        text = path.read_bytes() if path.exists() else b""
        until = time.monotonic() + 15
        while time.monotonic() < until:
            if select.select([master], [], [], 0.2)[0]:
                text += os.read(master, 65536)
            if all(re.search(marker, screen(text)) for marker in markers):
                break
        path.write_bytes(text)
        cells = screen(text)
        assert all(re.search(marker, cells) for marker in markers), (name, markers, cells)


def viewer_observation(transcript, target):
    cells = screen(transcript)
    selected = re.search(rb"Peer +([0-9a-f-]{36}) +Label", cells)
    sequence = re.search(rb"\bSeq +(\d+)", cells)
    cpu = re.search(rb"ops-mon +\[([A-Z]+)\] age=(\d+)ms cpu=[0-9.]+%", cells)
    if selected and selected[1].decode() == target and sequence:
        state, age = (cpu[1].decode(), int(cpu[2])) if cpu else ("unavailable", None)
        return int(sequence[1]), state, age
    return None


def check_viewer_resume(baseline, reference, rendered):
    assert rendered, "resumed viewer did not draw a new sample"
    assert reference >= baseline + 4, (baseline, reference)
    previous = reference - 1
    for sequence, state, age in rendered:
        assert sequence > previous, (baseline, reference, rendered)
        assert state == "FRESH" and age <= 5000, (baseline, reference, rendered)
        previous = sequence


def paused_viewer(trial, console, process, remote, target, healthy):
    # Only complete terminal draws count. A PTY read can cut a cursor update in half.
    path = trial.root / "ops-man.pty"
    text = path.read_bytes()
    process.send_signal(signal.SIGSTOP)
    try:
        def stopped_by_signal():
            event = os.waitid(os.P_PID, process.pid, os.WSTOPPED | os.WNOHANG)
            return event and event.si_status == signal.SIGSTOP

        wait_for(stopped_by_signal, "could not suspend installed Ops Man viewer", timeout=2)
        while select.select([console], [], [], 0)[0]:
            text += os.read(console, 65536)
        observation = viewer_observation(text, target)
        assert observation and observation[1] == "FRESH", observation
        baseline = observation[0]
        reference = trial.observe(remote, lambda f: healthy(f) and f["seq"] >= baseline + 4,
                                  timeout=30)["seq"]
        assert not select.select([console], [], [], 0)[0], "suspended viewer drew new output"
    finally:
        process.send_signal(signal.SIGCONT)

    marker = b"\x1b[?25l"
    offset = max(0, len(text) - len(marker) + 1)
    rendered = []
    begin = time.monotonic()
    until = begin + 3
    while time.monotonic() < until:
        if not select.select([console], [], [], 0.1)[0]:
            continue
        text += os.read(console, 65536)
        while (end := text.find(marker, offset)) >= 0:
            offset = end + len(marker)
            observation = viewer_observation(text[:offset], target)
            if observation and observation[0] != baseline:
                if not rendered or observation[0] != rendered[-1][0]:
                    rendered.append(observation)
    path.write_bytes(text)
    check_viewer_resume(baseline, reference, rendered)
    reject(check_viewer_resume, baseline, reference, [(baseline + 1, "FRESH", 50), *rendered])
    print("Suspended Ops Man viewer baseline/reference and resumed (seq, state, age ms)",
          baseline, reference, rendered, flush=True)


@contextmanager
def fake_sleepi(path):
    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind(str(path))
        listener.listen()
        listener.settimeout(10)
        try:
            yield listener
        finally:
            path.unlink()


def sleepi_reply(listener, payload):
    conn, _ = listener.accept()
    conn.settimeout(2)
    assert conn.recv(256) == line({"op": "summary"})
    conn.sendall(payload)
    return conn


def service_control(trial, local, origin, sleepi, listening, fresh):
    stop(sleepi)
    assert trial.result("a", "sleepi", "status")[0]["state"] == "unreachable"
    path = listening / "mesh-summary.sock"
    for label, version, age, extras in (
        ("unsupported", 2, 0, {}),
        ("expired", 1, 60001, {}),
        ("private", 1, 0, {"service": "synthetic-private"}),
    ):
        with fake_sleepi(path) as listener:
            payload = line(dict(ok=True, document=dict(version=version, providers={
                "sleepi": dict(age_ms=age, awake=0, asleep=1, **extras),
            })))
            with sleepi_reply(listener, payload):
                frame = trial.observe(local, lambda f: f["seq"] > fresh["seq"])
            assert "sleepi" not in frame["providers"] and "ops-mon" in frame["providers"], frame
            fresh = frame
            print("Sleepi", label, "with healthy Ops Mon", frame["seq"], flush=True)
    with fake_sleepi(path) as listener:
        with sleepi_reply(listener, b'{"ok":') as conn:
            started = time.monotonic()
            assert conn.recv(1) == b""
            ms = (time.monotonic() - started) * 1000
            assert 400 <= ms <= 850, ms
            frame = trial.observe(local, lambda f: f["seq"] > fresh["seq"])
            assert "sleepi" not in frame["providers"] and "ops-mon" in frame["providers"], frame
            print("Sleepi held response timeout ms", round(ms), flush=True)
        with sleepi_reply(listener, b'{"ok":') as conn:
            started = time.monotonic()
            stop(origin)
            try:
                remaining = conn.recv(1)
            except ConnectionResetError:
                remaining = b""
            assert remaining == b""
            ms = (time.monotonic() - started) * 1000
            assert ms < 300, ms
            print("Sleepi held response cancelled on shutdown ms", round(ms), flush=True)



@contextmanager
def substitute_sampler(trial, node, script=None):
    installed = trial.binary(node, "ops-mon").resolve(strict=True)
    backup = installed.with_name("ops-mon.test-backup")
    installed.rename(backup)
    try:
        if script is not None:
            installed.write_text(script)
            installed.chmod(0o700)
        yield
    finally:
        installed.unlink(missing_ok=True)
        backup.rename(installed)


def cancellation(root, expect_retained):
    with ExitStack() as stack:
        trial = Trial(root, stack)
        pidfile = root / "held-sampler.pid"
        pidfile.unlink(missing_ok=True)
        script = "#!/bin/sh\nprintf '%s\n' \"$$\" > " + shlex.quote(str(pidfile)) + "\nexec sleep 30\n"
        with substitute_sampler(trial, "a", script):
            broker = trial.start("a", "meshd", "run", "--persistent")
            wait_for(trial.socket("a").exists, "cancellation broker did not bind")
            with socket.socket(socket.AF_UNIX) as client:
                client.connect(str(trial.socket("a")))
                client.sendall(line(dict(version=1, op="subscribe", client=str(uuid.uuid4()),
                                         capabilities=["ops-mon.sample"])))
                wait_for(pidfile.exists, "held sampler did not launch")
                pid = int(pidfile.read_text())
                assert Path(f"/proc/{pid}").exists()
            started = time.monotonic()

            def cancelled():
                wait_for(lambda: not Path(f"/proc/{pid}").exists(),
                         "last subscriber left a sampler behind", timeout=0.3)

            if expect_retained:
                reject(cancelled)
                wait_for(lambda: not Path(f"/proc/{pid}").exists(),
                         "prior broker did not reap on read timeout", timeout=3)
            else:
                cancelled()
                check_reaped(pid)
            assert broker.poll() is None, "persistent broker stopped with its last subscriber"
            print("Last user dropped, sampler reaped ms", round((time.monotonic()-started)*1000),
                  "held-control" if expect_retained else "fixed", flush=True)
            stop(broker)



def relay_controls(trial, stack, advertisements, remote, target):
    names = ("empty", "replay", "private", "unsupported")
    identities = {name: (str(uuid.uuid4()), str(uuid.uuid4())) for name in names}
    calls = defaultdict(int)

    def reply(name, request):
        assert request == b"next\n", request
        calls[name] += 1
        peer, session = identities[name]
        sample = {"age_ms": 14001, "cpu_percent": 0}
        if name == "private":
            sample["hostname"] = "synthetic-private"
        return line(dict(version=2 if name == "unsupported" else 1, peer=peer, session=session,
                         seq=1, providers={} if name == "empty" else {"ops-mon": sample}))

    for name in names:
        endpoint = stack.enter_context(server(lambda request, name=name: reply(name, request)))
        peer, session = identities[name]
        advertisements[peer] = dict(peer=peer, instance=session, endpoint=endpoint,
                                    reachable=True, ttl_seconds=15)

    seen = {}
    def controls_arrived(frame):
        if frame["peer"] in {identities[name][0] for name in ("empty", "replay")}:
            seen[frame["peer"]] = frame
        return len(seen) == 2

    trial.observe(remote, controls_arrived)
    empty = seen[identities["empty"][0]]
    assert empty["providers"] == {}, empty
    replay = seen[identities["replay"][0]]
    assert replay["providers"]["ops-mon"]["cpu_percent"] == 0, replay
    first_age = replay["providers"]["ops-mon"]["age_ms"]
    wait_for(lambda: all(calls[name] >= 2 for name in names), "relay controls not polled twice",
             timeout=14)
    time.sleep(1.2)
    with ExitStack() as readers:
        new_subscriber = trial.reader("b", stack=readers)
        later = trial.observe(new_subscriber, lambda f: f["peer"] == identities["replay"][0])
    later_age = later["providers"]["ops-mon"]["age_ms"]
    assert later["seq"] == replay["seq"] == 1 and later_age > max(15000, first_age), later
    peers = trial.result("b", "meshd", "peers", "--json")["peers"]
    actual = {peer["peer"]: peer["telemetry"] for peer in peers}
    assert all(actual[identities[name][0]] == "rejected" for name in ("private", "unsupported")), actual
    assert actual[identities["empty"][0]] == "validated", actual
    trial.observe(remote, lambda f: f["peer"] == target and set(f["providers"]) == set(FIELDS))
    print("Relay controls empty discovery, rejected private and unsupported, measured zero ages",
          first_age, later_age, flush=True)

def resource_control(trial, rcop, remote, target, previous, rcop_args):
    stop(rcop)
    path = trial.root / "ra/resource-cop/mesh-summary.sock"
    with socket.socket(socket.AF_UNIX) as conn:
        conn.settimeout(4)
        conn.connect(str(path))
        sample = dict(age_ms=51000, pressure="below_advisory", governor_level="l0_healthy",
                      capacity=dict(ram="ample", disk="ample", build_slots="available",
                                    startup_slot="available"))
        original = dict(version=1, peer=str(uuid.uuid4()), session=str(uuid.uuid4()),
                        seq=1, providers={"resource-cop": sample})
        began = time.monotonic()
        conn.sendall(line(original))
        next_frame = lambda f: f["peer"] == target and f["seq"] > previous
        frame = trial.observe(remote, lambda f: next_frame(f) and
                              f["providers"].get("resource-cop", {}).get("age_ms", 0) >= 51000)
        reset_age = {"resource-cop": sample | {"age_ms": 0}}
        for change in [
            original | {"version": 2, "seq": 2, "providers": reset_age},
            original | {"seq": 2, "providers": {
                "resource-cop": reset_age["resource-cop"] | {"private": "synthetic"}
            }},
            original | {"providers": reset_age},
        ]:
            conn.sendall(line(change))
        held = time.monotonic()
        conn.sendall(b'{"version":')
        assert conn.recv(1) == b""
        elapsed = (time.monotonic() - held) * 1000
        assert 1800 <= elapsed <= 2600, elapsed
        print("Resource Cop partial closed ms", round(elapsed), "old age", frame["providers"]["resource-cop"]["age_ms"], flush=True)
        expired = trial.observe(remote, lambda f: next_frame(f) and f["seq"] > frame["seq"] and
                                "resource-cop" not in f["providers"])
        assert {"sleepi", "ops-mon"} <= expired["providers"].keys(), expired
        assert 9 <= time.monotonic() - began <= 17, expired
        print("Resource Cop replay, version and privacy rejected; expired at seconds",
              round(time.monotonic()-began, 2), flush=True)
    standalone = trial.start("a", "resource-copd", "--standalone", *rcop_args)
    wait_for((trial.root / "ra/resource-cop/daemon.sock").exists, "standalone snapshot daemon unavailable")
    assert trial.result("a", "rcop", "snapshot", "--json")["capacity"]["lease_count"] == 0
    alone = trial.observe(remote, lambda f: next_frame(f) and f["seq"] > expired["seq"])
    assert "resource-cop" not in alone["providers"], alone
    stop(standalone)
    restarted = trial.start("a", "resource-copd", *rcop_args)
    frame = trial.observe(remote, lambda f: next_frame(f) and f["seq"] > alone["seq"] and
                          set(f["providers"]) == set(FIELDS))
    print("Resource Cop standalone and automatic restart", frame["providers"]["resource-cop"], flush=True)
    return restarted


@contextmanager
def readiness(port):
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.end_headers()

        def log_message(self, *_):
            pass

    with http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler) as upstream:
        thread = threading.Thread(target=upstream.serve_forever)
        thread.start()
        try:
            yield
        finally:
            upstream.shutdown()
            thread.join()


def main(root, viewer_only=False):
    assert {name for _, name in socket.if_nameindex()} == {"lo"}, "requires isolated loopback"
    with ExitStack() as stack:
        trial = Trial(root, stack)
        service_id = "synthetic-private-name"
        config = root / "ha/.sleepi/config.json"
        config.parent.mkdir(mode=0o700, exist_ok=True)
        with socket.socket() as reservation:
            reservation.bind(("127.0.0.1", 0))
            upstream = reservation.getsockname()[1]
        with socket.socket() as reservation:
            reservation.bind(("127.0.0.1", 0))
            port = reservation.getsockname()[1]
        config.write_text(json.dumps({"services": [{
            "id": service_id, "listen": f"127.0.0.1:{port}",
            "upstream": f"http://127.0.0.1:{upstream}", "on_boot": "asleep",
            "idle": {"probe": {"type": "command", "argv": ["/bin/false"]}, "poll_seconds": 1},
            "start": {"argv": ["/bin/true"]}, "stop": {"argv": ["/bin/true"]},
            "ready": {"probe": {"type": "http", "url": f"http://127.0.0.1:{upstream}/health"},
                      "deadline_seconds": 10, "absent_probe": {"argv": ["/bin/true"]}},
        }]}))
        trial.check_local_sample()
        installed = trial.binary("a", "ops-mon").resolve()
        broker_required = f"#!/bin/sh\ntest -S {shlex.quote(str(trial.socket('a')))} || exit 77\n"
        broker_required += f"exec {shlex.quote(str(installed.with_name('ops-mon.test-backup')))} \"$@\"\n"
        with substitute_sampler(trial, "a", broker_required):
            reject(trial.check_local_sample)
        assert trial.result("a", "sleepi", "--check", check=False)["observation_source"] == "offline"
        assert trial.result("a", "sleepi", "summary")["providers"] == {}
        assert trial.result("a", "ops-man", "services", check=False)["data"]["services"][0]["state"] == "unreachable"
        assert not trial.socket("a").exists()

        advertisements = {}

        def directory(request):
            item = json.loads(request)["advertise"]
            advertisements[item["peer"]] = dict(item, reachable=True, ttl_seconds=15)
            return line(dict(version=1, participants=list(advertisements.values())))

        address = stack.enter_context(server(directory))

        def broker(node, trace=False):
            process = trial.start(node, "meshd", "run", "--persistent", "--listen",
                                  "lo=127.0.0.1:0", "--tailnet-directory", address, trace=trace)
            wait_for(trial.socket(node).exists, "installed broker failed to bind")
            return process

        trial.trace.unlink(missing_ok=True)
        origin = broker("a", trace=True)
        receiver = broker("b")
        target = trial.result("a", "meshd", "status", "--json")["local"]["peer"]
        local = trial.reader("a")
        remote = trial.reader("b")
        slow = trial.reader("a", slow=True)
        rcop_args = ("--disable-governor", "--incidents-dir", root / "history", "--sample-interval-ms", "1000")
        rcop = trial.start("a", "resource-copd", *rcop_args)
        state = root / f"state-{uuid.uuid4()}"
        sleepi = trial.start("a", "sleepi", "--state-dir", state)
        sleepi_socket = root / f"ra/sleepi-{os.getuid()}/mesh-summary.sock"
        wait_for(sleepi_socket.exists, "Sleepi passive socket missing")
        with socket.socket(socket.AF_UNIX) as passive:
            passive.settimeout(2)
            passive.connect(str(sleepi_socket))
            passive.sendall(line({"op": "summary"}))
            print("Native Sleepi passive", json.loads(passive.recv(4096)), flush=True)
        wait_for((root / "ra/resource-cop/daemon.sock").exists, "Resource Cop daemon socket missing")
        rcop_sample = trial.result("a", "rcop", "snapshot", "--json")
        print("Native Resource Cop pressure", rcop_sample.get("pressure"), flush=True)
        all_three = lambda f: set(f["providers"]) == set(FIELDS)
        healthy = lambda f: f["peer"] == target and all_three(f)
        first = trial.observe(local, healthy)
        assert first["providers"]["sleepi"]["awake"] == 0, first
        other = trial.observe(remote, healthy)
        print("Three real providers on receiver", json.dumps(other["providers"]), flush=True)
        assert trial.result("a", "rcop", "snapshot", "--json")["capacity"]["lease_count"] == 0
        print("idle", end=" ", flush=True)
        trial.cpu_window(time.monotonic(), other["providers"]["ops-mon"])

        for transcript in root.glob("*.pty"):
            transcript.unlink()
        viewer, om = trial.tty("b", "ops-mon", "--mesh")
        console, man = trial.tty("b", "ops-man", "tui", "--mesh", "--ascii", "--no-color")
        trial.rendered(viewer, "ops-mon", target[:8].encode(), rb"cpu +[0-9.]+%", rb"mem +[0-9.]+[GM]iB")
        receiver_peer = trial.result("b", "meshd", "status", "--json")["local"]["peer"]
        detail = (rb"cpu=[0-9.]+%", rb"mem=[0-9.]+", b"pressure=normal", b"awake=0", b"asleep=1")
        trial.rendered(console, "ops-man", b"MESH FLOOR", target[:8].encode(), b"rc:OK", b"sl:OK")
        if not all(re.search(marker, screen((root / "ops-man.pty").read_bytes())) for marker in detail):
            os.write(console, b"\x1b[B" if receiver_peer < target else b"\x1b[A")
        trial.rendered(console, "ops-man", *detail)
        print("Both installed viewers rendered live CPU and memory", flush=True)
        if viewer_only:
            paused_viewer(trial, console, man, remote, target, healthy)
            return

        def series(label, seq):
            started = time.monotonic()
            for _ in range(3):
                frame = trial.observe(remote, lambda f: healthy(f) and f["seq"] > seq)
                seq = frame["seq"]
                print(label, end=" ", flush=True)
                if trial.cpu_window(time.monotonic(), frame["providers"]["ops-mon"], started):
                    return seq
                print("discarded window spanning workload transition", flush=True)
            raise AssertionError(f"no complete sampler window during {label}")

        load = subprocess.Popen([sys.executable, "-c", "while True: pass"], env=trial.env("a"))
        stack.callback(stop, load)
        seq = series("CPU load", other["seq"])
        allocation = subprocess.Popen(
            [sys.executable, "-c", "import time; blob=bytearray(256*1024**2); time.sleep(60)"],
            env=trial.env("a"),
        )
        stack.callback(stop, allocation)
        def allocation_resident():
            pages = int(Path(f"/proc/{allocation.pid}/statm").read_text().split()[1])
            return pages * os.sysconf("SC_PAGE_SIZE") >= 256 * 1024**2

        wait_for(allocation_resident, "allocation worker did not fault in 256 MiB")
        seq = series("256 MiB held", seq)
        stop(load)
        stop(allocation)
        seq = series("released", seq)
        sequence = trial.observe(local, lambda f: f["seq"] >= seq)["seq"]
        pending = trial.observe(slow, lambda f: f["peer"] == target)["seq"]
        current = trial.observe(slow, healthy)["seq"]
        check_latest(pending, current, sequence)
        reject(check_latest, pending, pending + 1, sequence)
        print("Slow reader pending/current/reference", pending, current, sequence, flush=True)

        paused_viewer(trial, console, man, remote, target, healthy)
        relay_controls(trial, stack, advertisements, remote, target)

        with readiness(upstream):
            trial.command("a", "sleepi", "wake", service_id)
            awake = trial.observe(remote, lambda f: healthy(f) and f["providers"]["sleepi"]["awake"] == 1)
            assert awake["providers"]["sleepi"]["asleep"] == 0, awake
            print("Packaged Sleepi wake reached receiver", awake["providers"]["sleepi"], flush=True)
            rcop = resource_control(trial, rcop, remote, target, awake["seq"], rcop_args)

        with substitute_sampler(trial, "a"):
            missing = trial.observe(remote, lambda f: f["peer"] == target and
                                    set(f["providers"]) == {"resource-cop", "sleepi"})
            print("Missing Ops Mon producer with healthy siblings", missing["seq"], flush=True)
        warmup = line(dict(version=1, age_ms=0, warming_up=True, memory_available_bytes=123))
        with substitute_sampler(trial, "a", "#!/bin/sh\nprintf '%s' " + shlex.quote(warmup.decode()) + "\n"):
            warming = trial.observe(remote, lambda f: healthy(f) and f["seq"] > missing["seq"])
            assert warming["providers"]["ops-mon"]["memory_available_bytes"] == 123, warming
            assert "cpu_percent" not in warming["providers"]["ops-mon"], warming
            status = trial.result("a", "meshd", "status", "--json")
            assert status["local"]["cpu_percent"]["state"] == "warming", status
            print("Warmup CPU omitted from receiver frame with available memory", flush=True)
        listener_dir = root / f"ra/sleepi-{os.getuid()}"
        service_control(trial, local, origin, sleepi, listener_dir,
                        trial.observe(local, healthy))
        stop(rcop)
        stop(om)
        stop(man)
        stop(receiver)
        for node in ("a", "b"):
            assert not trial.socket(node).exists()
        check_reaped(origin.pid)
        check_reaped(receiver.pid)
        reject(check_reaped, os.getpid())
        trial.check_local_sample()
        bad_wire = json.loads(json.dumps(first))
        bad_wire["providers"]["sleepi"]["service"] = service_id
        reject(check_projection, bad_wire)


if __name__ == "__main__":
    job = Path(sys.argv[1]).resolve(strict=True)
    assert {name for _, name in socket.if_nameindex()} == {"lo"}, "requires isolated loopback"
    if len(sys.argv) == 2:
        main(job)
        cancellation(job, False)
    elif sys.argv[2] == "--viewer-only":
        main(job, viewer_only=True)
    else:
        assert sys.argv[2] in {"--cancel-only", "--expect-retained"}
        cancellation(job, sys.argv[2] == "--expect-retained")
