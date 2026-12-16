"""Run installed action binding against disposable real Sleepi daemons."""
import argparse
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import shlex
import subprocess
import sys
from tempfile import TemporaryDirectory
import time


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


# The fixture changes state only after the action invocation has entered this shim.
# In the known-bad control only, forward the original unbound command shape.
SHIM = """
import json
import os
from pathlib import Path
import subprocess
import sys
import time
folder = Path(sys.argv[1])
launcher, config = sys.argv[2:4]
args = sys.argv[4:]
if args[0] in ("wake", "cancel"):
    with (folder / "dispatch.jsonl").open("a") as log:
        log.write(json.dumps(args) + "\\n")
    if (folder / "armed").exists():
        (folder / "arrived").touch()
        while not (folder / "release").exists():
            time.sleep(0.002)
        if (folder / "unbound").exists():
            args = args[:2]
        result = subprocess.run([launcher, *args, "--config", config], capture_output=True)
        (folder / "forwarded.json").write_text(json.dumps({
            "exit": result.returncode,
            "stderr": result.stderr.decode(errors="replace"),
        }))
        sys.stdout.buffer.write(result.stdout)
        sys.stderr.buffer.write(result.stderr)
        sys.exit(result.returncode)
os.execv(launcher, [launcher, *args, "--config", config])
"""


def exercise(root, args, runtime, race=None, unbound=False, interactive=False):
    from tests.p18_rehearsal import CleanupTracker, verify_cleanup_state
    from tests.p22_admission import _provider
    from tests.p22_comparison import (
        _free_port, _http_get, _install, _stop_proc, _wait_tcp, _wait_wake_form,
        _write_config, _write_loopback_service,
    )
    from tests.p22_recovery import _launches

    launcher, env, _, proof = _install(runtime, root, args.native, args.wheels)
    front, peer_front, upstream, peer_upstream = ports = [_free_port() for _ in range(4)]
    assert len(set(ports)) == len(ports)
    config = root / "cfg.json"
    svc, peer = root / "svc", root / "peer"
    configs = []
    stop_commands = []
    for folder, listen, backend in ((svc, front, upstream), (peer, peer_front, peer_upstream)):
        start, stop, idle, absent = _write_loopback_service(folder, upstream_port=backend)
        stop_commands.append(stop)
        _write_config(config, listen_port=listen, upstream_port=backend, start_sh=start,
                      stop_sh=stop, idle_sh=idle, absent_sh=absent, hold_seconds=30)
        configs.extend(json.loads(config.read_text())["services"])
    socket = root / "p.sock"
    configs[0]["admission"] = dict(socket=str(socket), memory_bytes=1024, wait_seconds=30,
                                  destination=str(svc), expected_bytes=1024)
    configs[1].update(id="peer", on_boot="awake")
    config.write_text(json.dumps({"services": configs}))
    url = f"http://127.0.0.1:{front}/"
    shim = root / "shim"
    shim.mkdir()
    script = shim / "barrier.py"
    script.write_text(SHIM)
    wrapper = shim / "sleepi"
    wrapper.write_text("#!/bin/sh\nexec " + shlex.join([
        sys.executable, str(script), str(root), *launcher, str(config),
    ]) + ' "$@"\n')
    wrapper.chmod(0o700)
    ops_env = dict(env, PATH=f"{shim}:{env['PATH']}")
    log = root / "dispatch.jsonl"

    def daemon():
        with (root / "daemon.log").open("ab") as output:
            return subprocess.Popen([*launcher, "--config", str(config)], cwd=root, env=env,
                                    stdout=output, stderr=output)

    def client(*request):
        return subprocess.run([*launcher, *request, "--config", str(config)], cwd=root,
                              env=env, capture_output=True, check=True, timeout=5, text=True)

    def status():
        return {r["id"]: r for r in json.loads(client("status").stdout)}

    def wait(predicate, seconds=5):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            try:
                value = predicate()
                if value:
                    return value
            except (ValueError, subprocess.CalledProcessError):
                pass
            time.sleep(0.006)
        raise AssertionError("fixture did not reach expected state")

    def actions():
        return [json.loads(line) for line in log.read_text().splitlines()]

    def command(verb):
        return [str(args.ops_man), verb, "--id", "bench", "--controls", "--json", "--confirm"]

    def confirmed(verb):
        result = subprocess.run(command(verb), cwd=root, env=ops_env, capture_output=True,
                                timeout=10, text=True)
        report = json.loads(result.stdout)
        assert result.returncode == 0, report
        assert report["data"]["dispatched"] and report["outcome"] == "ok", report
        return report

    def counts():
        return [_launches(svc / "starts"), _launches(peer / "starts")]

    def peer_intact(expected):
        row = status()["peer"]
        assert row["state"] == "ready" and row["daemon_instance"] == expected
        assert counts()[1] == 1

    with _provider(socket, "pressure") as provider:
        proc = daemon()
        pending = None
        try:
            _wait_tcp(front)
            _wait_wake_form(url)
            initial = wait(lambda: ready_peer(status()))
            owner = initial["bench"]["daemon_instance"]
            assert initial["bench"].get("operator_binding") == (1 if runtime == "rust" else None)
            if interactive:
                from terminal import ENTER, ESC, terminal

                confirmed("wake")
                pending_wait = wait(lambda: status()["bench"]["pending_wait"])
                with terminal(str(args.ops_man), (120, 40), None, ("--controls",), **ops_env) as ui:
                    ui.wait("[CONTROLS]", "Sleepi [FRESH]", timeout=8)
                    ui.wait("SERVICES / INSPECT", "bench", keys=b"3" + ENTER)
                    ui.wait("CONFIRM / SLEEPI", "bench", "cancel", keys=b"c")
                    ui.wait("Confirmation canceled", keys=ESC)
                    assert status()["bench"]["pending_wait"] == pending_wait
                    assert len(actions()) == 1 and counts() == [0, 1]
                    ui.wait("CONFIRM / SLEEPI", "bench", "cancel", keys=b"c")
                    ui.wait("Last action", "cancel", "accepted", keys=b"y", timeout=8)
                    ui.quit()
                assert canceled(status()["bench"])
                assert counts() == [0, 1]
                peer_intact(initial["peer"]["daemon_instance"])
                provider.fault = None
                with terminal(str(args.ops_man), (120, 40), None, ("--controls",), **ops_env) as ui:
                    ui.wait("[CONTROLS]", "Sleepi [FRESH]", timeout=8)
                    ui.wait("SERVICES / INSPECT", "bench", keys=b"3" + ENTER)
                    ui.wait("CONFIRM / SLEEPI", "bench", "wake", keys=b"w")
                    ui.wait("Confirmation canceled", keys=ESC)
                    assert len(actions()) == 2 and counts() == [0, 1]
                    ui.wait("CONFIRM / SLEEPI", "bench", "wake", keys=b"w")
                    ui.wait("Last action", "wake", "ready", keys=b"y", timeout=8)
                    ui.quit()
                wait(lambda: _http_get(url) == (200, b"hello-sleepi"))
                assert counts() == [1, 1]
                peer_intact(initial["peer"]["daemon_instance"])
                trace = actions()
                expected_cancel = ["cancel", "bench"]
                expected_wake = ["wake", "bench"]
                if runtime == "rust":
                    expected_wake += ["--daemon-instance", owner]
                    expected_cancel += [
                        "--daemon-instance", owner,
                        "--wait-identity", pending_wait["identity"],
                        "--wait-generation", str(pending_wait["generation"]),
                    ]
                assert trace == [expected_wake, expected_cancel, expected_wake], trace
                return {"launch_counts": counts(), "dispatch_lengths": [len(x) for x in trace],
                        "install": proof}
            if not race:
                confirmed("wake")
                wait(lambda: status()["bench"]["pending_wait"])
                confirmed("cancel")
                after_cancel = wait(lambda: canceled(status()["bench"]))
                assert after_cancel["state"] != "ready"
                assert counts() == [0, 1]
                peer_intact(initial["peer"]["daemon_instance"])
                trace = actions()
                assert [item[:2] for item in trace] == [["wake", "bench"], ["cancel", "bench"]]
                if runtime == "python":
                    assert all(len(item) == 2 for item in trace)
                else:
                    assert trace[0][2:] == ["--daemon-instance", owner]
                    assert trace[1][2:4] == ["--daemon-instance", owner]
                    assert len(trace[1]) == 8
                provider.fault = None
                confirmed("wake")
                wait(lambda: _http_get(url) == (200, b"hello-sleepi"))
                assert counts() == [1, 1]
                peer_intact(initial["peer"]["daemon_instance"])
                assert actions() == trace + [trace[0]]
                return {"launch_counts": counts(), "dispatch_lengths": [len(x) for x in actions()],
                        "install": proof}

            previous = None
            if race == "cancel":
                client("wake", "bench")
                previous = wait(lambda: status()["bench"]["pending_wait"])
            (root / "armed").touch()
            if unbound:
                (root / "unbound").touch()
            pending = subprocess.Popen(command(race), cwd=root, env=ops_env, text=True,
                                       stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            wait(lambda: (root / "arrived").exists(), seconds=5)
            start = time.monotonic()
            if race == "wake":
                _stop_proc(proc)
                proc = daemon()
                replacement = wait(lambda: replacement_daemon(status(), owner), seconds=1.4)
                provider.fault = None
            else:
                client("cancel", "bench")
                wait(lambda: canceled(status()["bench"]), seconds=1.4)
                client("wake", "bench")
                replacement = wait(lambda: replacement_wait(status(), previous), seconds=1.4)
            before = status()
            releases_before = len([r for _, r, _ in provider.trace if r["op"] == "release"])
            begins_before = counts()
            (root / "release").touch()
            elapsed_ms = (time.monotonic() - start) * 1000
            stdout, _ = pending.communicate(timeout=8)
            result = json.loads(stdout)
            trace = actions()
            assert len(trace) == 1, trace
            assert trace[0][:4] == [race, "bench", "--daemon-instance", owner], trace
            if race == "cancel":
                assert trace[0][4:] == ["--wait-identity", previous["identity"],
                                         "--wait-generation", str(previous["generation"])]
            forwarded = json.loads((root / "forwarded.json").read_text())
            if unbound:
                assert forwarded["exit"] == 0, forwarded
                assert pending.returncode == 0 and result["outcome"] == "ok", result
                # Require the control to actually change the replacement. A refusal,
                # timeout or failure to reach the daemon cannot satisfy this check.
                if race == "wake":
                    wait(lambda: counts()[0] > begins_before[0])
                else:
                    wait(lambda: status()["bench"]["pending_wait"] is None)
                intact = False
            else:
                expected = ("daemon instance changed" if race == "wake"
                            else "stale or ineligible pending_wait")
                assert forwarded["exit"] != 0 and expected in forwarded["stderr"], forwarded
                assert pending.returncode == 5 and result["outcome"] == "indeterminate", result
                assert result["data"]["dispatched"] is True
                after = status()["bench"]
                assert after["daemon_instance"] == before["bench"]["daemon_instance"]
                assert after["state"] == before["bench"]["state"]
                assert after["pending_wait"] == before["bench"]["pending_wait"]
                assert after["remaining_min_awake_seconds"] == before["bench"]["remaining_min_awake_seconds"]
                assert counts() == begins_before
                assert len([r for _, r, _ in provider.trace if r["op"] == "release"]) == releases_before
                if race == "cancel":
                    assert after["pending_wait"] == replacement
                    peer_intact(initial["peer"]["daemon_instance"])
                intact = True
            return {"outcome": result["outcome"], "dispatch_count": len(trace),
                    "replacement_ms": elapsed_ms, "replacement_intact": intact,
                    "provider_exit": forwarded["exit"], "provider_error": forwarded["stderr"].strip()}
        finally:
            if pending is not None and pending.poll() is None:
                pending.kill()
                pending.wait()
            _stop_proc(proc)
            for stop in stop_commands:
                subprocess.run([str(stop)], cwd=root, env=env, check=True, timeout=10)
            assert verify_cleanup_state(CleanupTracker(ports=list(ports)))["passed"]


def canceled(row):
    return row if row["pending_wait"] is None and row["state"] not in ("starting", "waiting") else None


def ready_peer(rows):
    return rows if rows["peer"]["state"] == "ready" else None


def replacement_daemon(rows, previous):
    row = rows["bench"]
    return row if row["state"] == "asleep" and row["daemon_instance"] != previous else None


def replacement_wait(rows, previous):
    wait = rows["bench"]["pending_wait"]
    return wait if wait and wait["identity"] != previous["identity"] else None


def main():
    parse = argparse.ArgumentParser(description=__doc__)
    for name in ("ops-man", "native", "wheels", "sleepi-source", "output"):
        parse.add_argument("--" + name, type=Path, required=True)
    parse.add_argument("--ordinary-only", action="store_true")
    args = parse.parse_args()
    for name in ("ops_man", "native", "wheels", "sleepi_source", "output"):
        setattr(args, name, getattr(args, name).resolve())
    sys.path.insert(0, str(args.sleepi_source))
    with TemporaryDirectory(prefix="p15-") as folder:
        root = Path(folder)
        out = {key: exercise(root / key, args, key) for key in ("python", "rust")}
        if args.ordinary_only:
            for runtime in ("python", "rust"):
                out[f"{runtime}-tui"] = exercise(root / (runtime + "-tui"), args, runtime,
                                                 interactive=True)
        for verb in (() if args.ordinary_only else ("wake", "cancel")):
            out[verb] = exercise(root / verb, args, "rust", verb)
            out["bad-" + verb] = exercise(root / ("bad-" + verb), args, "rust", verb, True)
            assert out[verb]["replacement_intact"] and not out["bad-" + verb]["replacement_intact"]
    args.output.write_text(json.dumps({
        "ops_man_sha256": digest(args.ops_man), "native_sha256": digest(args.native), "trials": out,
    }, indent=2) + "\n")


if __name__ == "__main__":
    main()
