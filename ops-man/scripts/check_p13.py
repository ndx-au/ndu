"""Bounded Ops Man PTY shutdown with active disposable providers."""

from mesh_observer_fixture import subscribe

import argparse
import fcntl
import os
from pathlib import Path
import pty
import select
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import termios
import time

TIMEOUT = 2.0


def gone(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return True
    return False


def kill(pid):
    if pid and not gone(pid):
        os.kill(pid, signal.SIGKILL)


def dashboard(binary, root, slave, mode):
    command = [binary, "tui"]
    env = dict(os.environ, PATH=str(root), HOME=str(root), NO_COLOR="1",
               NDU_MESHD_SOCKET=str(root / "mesh.sock"))
    for name in ("OPS_MAN_RCOP_MODE", "OPS_MAN_RCOP_SNAPSHOT"):
        env.pop(name, None)
    if mode == "ssh":
        command.extend(("--host", "fixture"))
    elif mode == "mesh":
        command.append("--mesh")
    return subprocess.Popen(
        command, cwd=root, stdin=slave, stdout=slave, stderr=slave,
        env=env, start_new_session=True,
    )


def owner_dashboard(binary, root, master, slave, mode):
    """The dashboard's parent is the only process retaining the PTY master."""
    reader, writer = os.pipe()
    owner = os.fork()
    if owner == 0:
        os.close(reader)
        try:
            process = dashboard(binary, root, slave, mode)
            os.write(writer, str(process.pid).encode())
            os.close(writer)
            os.close(slave)
            os.set_blocking(master, False)
            while process.poll() is None:
                try:
                    os.read(master, 65536)
                except BlockingIOError:
                    pass
                time.sleep(0.02)
        finally:
            os._exit(0)
    os.close(writer)
    os.close(master)
    try:
        ready, _, _ = select.select([reader], [], [], TIMEOUT)
        if not ready:
            raise AssertionError("PTY owner did not create its dashboard")
        return owner, int(os.read(reader, 64))
    except BaseException:
        kill(owner)
        os.waitpid(owner, 0)
        raise
    finally:
        os.close(reader)


def reap_adopted(pid):
    # On Linux the watchdog adopts the orphaned dashboard and fixture descendants.
    try:
        os.waitpid(pid, os.WNOHANG)
    except ChildProcessError:
        pass


def wait_gone(pid, deadline):
    while time.monotonic() < deadline:
        reap_adopted(pid)
        if gone(pid):
            return
        time.sleep(0.01)
    raise AssertionError(f"process {pid} survived the shutdown deadline")


def drain(master, wait):
    if master is None:
        time.sleep(wait)
    elif select.select([master], [], [], wait)[0]:
        os.read(master, 65536)


def wait_dashboard(proc, deadline, master):
    # Some PTYs hold less than one dashboard frame. A terminal emulator
    # would drain the frame while the dashboard is still running.
    while proc.poll() is None and time.monotonic() < deadline:
        drain(master, 0.01)
    return proc.wait(max(0, deadline - time.monotonic()))


def read_cpu_ticks(pid):
    try:
        fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    except FileNotFoundError:
        return None
    return int(fields[11]) + int(fields[12])


def trial(binary, case, mode, check_group):
    proc_fds = Path("/proc/self/fd")
    baseline_fds = len(list(proc_fds.iterdir())) if proc_fds.is_dir() else None
    with tempfile.TemporaryDirectory(prefix="ops-man-pty-") as directory:
        root = Path(directory)
        if mode == "mesh":
            listener = socket.socket(socket.AF_UNIX)
            listener.bind(str(root / "mesh.sock"))
            listener.listen()
            listener.settimeout(TIMEOUT)
        else:
            listener = None
            provider = root / ("ssh" if mode == "ssh" else "sleepi")
            provider.write_text(
                f"#!{sys.executable}\n"
                "from pathlib import Path\n"
                "import os, sys, time\n"
                + (
                    "assert '-oControlMaster=no' in sys.argv\n"
                    "assert '-oControlPath=none' in sys.argv\n"
                    if mode == "ssh" else ""
                )
                + (
                    "child = os.fork()\n"
                    "if child == 0:\n"
                    "    time.sleep(15)\n"
                    "    os._exit(0)\n"
                    "Path('descendant').write_text(str(child))\n"
                    if check_group else ""
                )
                + "Path('collector').write_text(str(os.getpid()))\n"
                + "time.sleep(15)\n"
            )
            provider.chmod(0o700)
        master, slave = pty.openpty()
        original = termios.tcgetattr(slave)
        flags = fcntl.fcntl(slave, fcntl.F_GETFL)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        owner = proc = pid = collector = descendant = stream = None
        try:
            if case == "owner-death":
                owner, pid = owner_dashboard(binary, root, master, slave, mode)
                master = None
            else:
                proc = dashboard(binary, root, slave, mode)
                pid = proc.pid
            if listener:
                stream, _ = listener.accept()
                subscribe(stream, b'{"partial":')
            else:
                deadline = time.monotonic() + TIMEOUT
                while collector is None and time.monotonic() < deadline:
                    try:
                        collector = int((root / "collector").read_text())
                    except (FileNotFoundError, ValueError):
                        drain(master, 0.01)
                assert collector and not gone(collector), "collector did not start"
                if check_group:
                    descendant = int((root / "descendant").read_text())
                    assert not gone(descendant), "fixture group member did not start"
            before = read_cpu_ticks(pid)
            idle_end = time.monotonic() + 0.20
            while (remaining := idle_end - time.monotonic()) > 0:
                drain(master, min(remaining, 0.01))
            after = read_cpu_ticks(pid)
            if before is not None and after is not None:
                assert after - before <= max(5, os.sysconf("SC_CLK_TCK") // 10)
            t0 = time.monotonic()
            if case == "quit":
                os.write(master, b"q")
            elif case == "term-stalled-output":
                termios.tcflow(slave, termios.TCOOFF)
                os.write(master, b"?")
                time.sleep(0.075)
                assert proc.poll() is None, "dashboard exited before SIGTERM"
                t0 = time.monotonic()
                os.kill(pid, signal.SIGTERM)
            elif case == "quit-stalled-output":
                termios.tcflow(slave, termios.TCOOFF)
                os.write(master, b"q")
            elif case == "term-incomplete-input":
                os.write(master, b"\x1b[")
                time.sleep(0.05)
                os.kill(pid, signal.SIGTERM)
            elif case == "hup":
                os.kill(pid, signal.SIGHUP)
            elif case == "owner-death":
                kill(owner)
                os.waitpid(owner, 0)
                owner = None
            else:
                os.close(master)
                master = None
            deadline = t0 + TIMEOUT
            if proc:
                result = wait_dashboard(proc, deadline, master)
                assert result == 0 or case in ("terminal-loss", "term-stalled-output") and result == 1, result
            else:
                wait_gone(pid, deadline)
            if collector:
                wait_gone(collector, deadline)
            if descendant:
                wait_gone(descendant, deadline)
            if stream:
                stream.settimeout(max(0.01, deadline - time.monotonic()))
                assert stream.recv(1) == b"", "subscription connection survived"
                assert (root / "mesh.sock").is_socket(), "borrowed listener was removed"
            if master is not None:
                assert termios.tcgetattr(slave) == original
                # The lifecycle guard changes only O_NONBLOCK. On Darwin
                # F_GETFL can expose other kernel flags after PTY I/O.
                restored = fcntl.fcntl(slave, fcntl.F_GETFL)
                assert restored & os.O_NONBLOCK == flags & os.O_NONBLOCK, (flags, restored)
            ticks = None if before is None or after is None else after - before
            print(f"{mode}/{case}: clean shutdown in {time.monotonic() - t0:.3f}s,"
                  f" CPU ticks during 0.20s idle window={ticks}", flush=True)
        finally:
            if stream:
                stream.close()
            if listener:
                listener.close()
            if case in ("term-stalled-output", "quit-stalled-output"):
                termios.tcflow(slave, termios.TCOON)
            kill(owner)
            if owner:
                os.waitpid(owner, 0)
            if proc:
                if proc.poll() is None:
                    proc.kill()
                proc.wait(TIMEOUT)
            elif pid:
                reap_adopted(pid)
                kill(pid)
                wait_gone(pid, time.monotonic() + TIMEOUT)
            # A failed assertion may precede complete publication of the PID.
            if collector is None and (root / "collector").is_file():
                recorded = (root / "collector").read_text()
                collector = int(recorded) if recorded.isdigit() else None
            if descendant is None and (root / "descendant").is_file():
                recorded = (root / "descendant").read_text()
                descendant = int(recorded) if recorded.isdigit() else None
            kill(collector)
            kill(descendant)
            if collector:
                wait_gone(collector, time.monotonic() + TIMEOUT)
            if descendant:
                wait_gone(descendant, time.monotonic() + TIMEOUT)
            if master is not None:
                os.close(master)
            os.close(slave)
    if baseline_fds is not None:
        assert len(list(proc_fds.iterdir())) == baseline_fds, "fixture descriptor leak"


def interrupt_watchdog(signum, frame):
    raise InterruptedError(f"watchdog interrupted by signal {signum}")


def main():
    signal.signal(signal.SIGTERM, interrupt_watchdog)
    signal.signal(signal.SIGINT, interrupt_watchdog)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda p: str(Path(p).resolve()))
    parser.add_argument("--case", choices=(
        "quit", "term-incomplete-input", "hup", "terminal-loss", "owner-death",
        "term-stalled-output", "quit-stalled-output",
    ))
    parser.add_argument("--mode", choices=("ssh", "local", "mesh"))
    args = parser.parse_args()
    linux = sys.platform.startswith("linux")
    if linux:
        import ctypes

        libc = ctypes.CDLL(None, use_errno=True)
        if libc.prctl(36, 1, 0, 0, 0) != 0:  # PR_SET_CHILD_SUBREAPER
            raise OSError(ctypes.get_errno(), "cannot make watchdog a child subreaper")
    cases = ("quit", "term-incomplete-input", "hup", "terminal-loss",
             "term-stalled-output", "quit-stalled-output")
    if linux:
        cases += ("owner-death",)
    for mode in (args.mode,) if args.mode else ("ssh", "local", "mesh"):
        for case in (args.case,) if args.case else cases:
            trial(args.binary, case, mode, linux and mode != "mesh")
    status = subprocess.run(
        [args.binary, "tui"], stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=TIMEOUT,
    )
    assert status.returncode != 0 and b"terminal is required" in status.stderr.lower()
    print("detached input rejected")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run with assertions enabled")
    main()
