"""P11 & P08-S07 pinned-provider qualification matrix and passivity harness.

Exercises real pinned, signed resource-cop (rcop + resource-copd) and sleepi
binaries inside an isolated /mnt/build scratch directory. Never falls back to
synthetic fixtures for live qualification cells.
"""

from __future__ import annotations

import argparse
import asyncio
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic


def resolve_tool(cli_val: str | None, env_key: str) -> Path:
    raw = cli_val or os.environ.get(env_key)
    if not raw:
        raise SystemExit(
            f"Missing pinned provider path for {env_key}. "
            f"Pass --{env_key.lower().replace('_', '-')} or set {env_key}."
        )
    path = Path(raw).resolve(strict=True)
    if not path.exists():
        raise SystemExit(f"{env_key} does not exist: {path}")
    return path


def run_ops_man(
    binary: Path,
    args: list[str],
    env: dict[str, str],
    cwd: Path,
    expected_code: int | tuple[int, ...] = 0,
) -> tuple[int, dict, str]:
    proc = subprocess.run(
        [str(binary), *args],
        env=env,
        cwd=cwd,
        capture_output=True,
        text=True,
        timeout=10,
    )
    allowed = (expected_code,) if isinstance(expected_code, int) else expected_code
    assert proc.returncode in allowed, (
        f"ops-man {args} returned {proc.returncode}, expected {allowed}\n"
        f"stdout={proc.stdout}\nstderr={proc.stderr}"
    )
    payload = json.loads(proc.stdout)
    assert payload.get("mode") == "live", f"Expected live mode, got {payload.get('mode')}"
    return proc.returncode, payload, proc.stderr


def digest_file(path: Path) -> tuple[str, int]:
    data = path.read_bytes()
    return hashlib.sha256(data).hexdigest(), path.stat().st_mtime_ns


def make_wrapper(dst: Path, target: Path, log: Path | None = None) -> None:
    lines = ["#!/bin/sh"]
    if log is not None:
        lines.append(f'echo "{dst.name} $*" >> "{log}"')
    lines.append(f'exec "{target}" "$@"')
    dst.write_text("\n".join(lines) + "\n")
    dst.chmod(0o700)


def make_json_shim(dst: Path, payload: object, exit_code: int = 0) -> None:
    body = json.dumps(payload)
    dst.write_text(
        f"#!{sys.executable} -I\n"
        f"import sys\n"
        f"sys.stdout.write({body!r} + '\\n')\n"
        f"sys.exit({exit_code})\n"
    )
    dst.chmod(0o700)


def run_matrix(
    binary: Path,
    rcop: Path,
    sleepi: Path,
    root: Path,
    home: Path,
    xdg_runtime: Path,
    journal_path: Path,
    sleepi_cfg: Path,
) -> dict[str, object]:
    bin_dir = root / "matrix-bin"
    bin_dir.mkdir(exist_ok=True)

    def env_for(rcop_mode: str | None = "snapshot") -> dict[str, str]:
        env = {
            "PATH": str(bin_dir),
            "HOME": str(home),
            "XDG_RUNTIME_DIR": str(xdg_runtime),
            "XDG_STATE_HOME": str(home),
            "TMPDIR": str(root),
            "TERM": "xterm-256color",
        }
        if rcop_mode:
            env["OPS_MAN_RCOP_MODE"] = rcop_mode
        return env

    def set_bins(use_rcop: bool, use_sleepi: bool) -> None:
        for name, enabled, target in [
            ("rcop", use_rcop, rcop),
            ("sleepi", use_sleepi, sleepi),
        ]:
            p = bin_dir / name
            p.unlink(missing_ok=True)
            if enabled:
                make_wrapper(p, target)

    results: dict[str, object] = {}

    # 1. Both providers healthy
    set_bins(True, True)
    _, caps, _ = run_ops_man(binary, ["capabilities", "--json"], env_for(), home, 0)
    _, doc, _ = run_ops_man(binary, ["doctor", "--json"], env_for(), home, 0)
    assert doc["sources"]["rcop"]["state"] == "fresh", doc
    assert doc["sources"]["rcop"]["version"] == "snapshot-v1", doc
    assert doc["sources"]["sleepi"]["state"] == "fresh", doc
    _, both, _ = run_ops_man(binary, ["status", "--json"], env_for(), home, 0)
    assert both["data"]["resources"]["observed_upstream_support"] is True, both
    assert both["data"]["journal_coverage"]["capacity"] == 256, both
    results["both_healthy"] = {
        "exit": 0,
        "rcop": both["sources"]["rcop"]["state"],
        "sleepi": both["sources"]["sleepi"]["state"],
        "journal_capacity": both["data"]["journal_coverage"]["capacity"],
        "commands": len(caps["data"]["commands"]),
    }

    # 2. rcop alone
    set_bins(True, False)
    _, rcop_only, _ = run_ops_man(binary, ["status", "--json"], env_for(), home, 3)
    assert rcop_only["sources"]["rcop"]["state"] == "fresh", rcop_only
    assert rcop_only["sources"]["sleepi"]["state"] == "unavailable", rcop_only
    run_ops_man(binary, ["resources", "--json"], env_for(), home, 0)
    results["rcop_alone"] = {
        "exit": 3,
        "rcop": rcop_only["sources"]["rcop"]["state"],
        "sleepi": rcop_only["sources"]["sleepi"]["state"],
    }

    # 3. sleepi alone
    set_bins(False, True)
    _, sleepi_only, _ = run_ops_man(binary, ["status", "--json"], env_for(), home, 3)
    assert sleepi_only["sources"]["rcop"]["state"] == "unavailable", sleepi_only
    assert sleepi_only["sources"]["sleepi"]["state"] == "fresh", sleepi_only
    run_ops_man(binary, ["services", "--json"], env_for(), home, 0)
    results["sleepi_alone"] = {
        "exit": 3,
        "rcop": sleepi_only["sources"]["rcop"]["state"],
        "sleepi": sleepi_only["sources"]["sleepi"]["state"],
    }

    # 4. Neither present
    set_bins(False, False)
    _, neither, _ = run_ops_man(binary, ["status", "--json"], env_for(), home, 4)
    assert neither["sources"]["rcop"]["state"] == "unavailable", neither
    assert neither["sources"]["sleepi"]["state"] == "unavailable", neither
    run_ops_man(binary, ["doctor", "--json"], env_for(), home, 0)
    results["neither"] = {
        "exit": 4,
        "rcop": neither["sources"]["rcop"]["state"],
        "sleepi": neither["sources"]["sleepi"]["state"],
    }

    # 5. Version mismatches (incompatible schema)
    make_json_shim(
        bin_dir / "rcop",
        {"schema_version": 2, "availability": "online", "freshness": "fresh", "sample_age_ms": 10},
    )
    make_json_shim(
        bin_dir / "sleepi",
        [{"schema": 2, "id": "A", "state": "ready", "reason": "ok", "min_awake_seconds": 10, "can_wake": False, "freshness": "live"}],
    )
    _, rcop_mm, _ = run_ops_man(binary, ["resources", "--json"], env_for(), home, 4)
    assert rcop_mm["sources"]["rcop"]["state"] == "unsupported", rcop_mm
    assert "resources" not in rcop_mm["data"], rcop_mm
    _, sleepi_mm, _ = run_ops_man(binary, ["services", "--json"], env_for(), home, 4)
    assert sleepi_mm["sources"]["sleepi"]["state"] == "unsupported", sleepi_mm
    assert "services" not in sleepi_mm["data"], sleepi_mm
    results["version_mismatch"] = {"rcop": "unsupported", "sleepi": "unsupported"}

    # 6. Permission failures (chmod 000 on journal and sleepi config)
    set_bins(True, True)
    journal_path.chmod(0o000)
    sleepi_cfg.chmod(0o000)
    try:
        _, rcop_perm, _ = run_ops_man(binary, ["resources", "--json"], env_for(None), home, 4)
        assert rcop_perm["sources"]["rcop"]["state"] == "denied", rcop_perm
        _, sleepi_perm, _ = run_ops_man(binary, ["services", "--json"], env_for(None), home, 4)
        assert sleepi_perm["sources"]["sleepi"]["state"] == "denied", sleepi_perm
        results["permission_denied"] = {"rcop": "denied", "sleepi": "denied"}
    finally:
        journal_path.chmod(0o600)
        sleepi_cfg.chmod(0o600)

    # 7. Known-bad control: reject fixture/replay payload or incompatible version as pinned support
    proc = subprocess.run(
        [str(binary), "status", "--fixture", "demo", "--json"],
        env=env_for(),
        cwd=home,
        capture_output=True,
        text=True,
        timeout=10,
    )
    assert proc.returncode == 0
    fixture_payload = json.loads(proc.stdout)
    try:
        assert fixture_payload.get("mode") == "live", "fixture rejected as live pinned support"
    except AssertionError:
        pass
    else:
        raise AssertionError("Known-bad control failed: fixture payload was not rejected")

    return results


async def run_all(
    binary: Path,
    rcop: Path,
    resource_copd: Path,
    sleepi: Path,
    sleepi_src: Path,
) -> None:
    sys.path.insert(0, str(sleepi_src))
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from sleepi.config import load_config
    from tests.daemon_support import action_count, daemon, eventually
    from tests.startup_provider import Provider
    from tests.support import write_config
    from tests.test_admission import service
    from tests.test_operator import wait_state
    from journal_fixture import slot

    tmp_base = os.environ.get("TMPDIR")
    with TemporaryDirectory(dir=tmp_base) as raw_root:
        root = Path(raw_root)
        home = root / "home"
        xdg_runtime = root / "xdg"
        incidents_dir = home / "resource-cop" / "incidents"
        sleepi_cfg = home / ".sleepi" / "config.json"
        incidents_dir.mkdir(parents=True)
        xdg_runtime.mkdir(parents=True)
        sleepi_cfg.parent.mkdir(parents=True)

        journal_path = incidents_dir / "history-v1.ring"
        journal_path.write_bytes(slot())
        journal_path.chmod(0o600)

        os.environ.update(
            HOME=str(home),
            XDG_RUNTIME_DIR=str(xdg_runtime),
            XDG_STATE_HOME=str(home),
        )

        # Start disposable resource-copd (with its own daemon-incidents dir so
        # its background sampling does not conflate with the offline journal)
        daemon_incidents = root / "daemon-incidents"
        daemon_incidents.mkdir(parents=True)
        rcop_sock = xdg_runtime / "resource-cop" / "daemon.sock"
        rcop_sock.parent.mkdir(parents=True, exist_ok=True)
        rcop_daemon = await asyncio.create_subprocess_exec(
            str(resource_copd),
            "--socket",
            str(rcop_sock),
            "--incidents-dir",
            str(daemon_incidents),
            env={**os.environ, "HOME": str(home), "XDG_RUNTIME_DIR": str(xdg_runtime)},
            stdout=asyncio.subprocess.DEVNULL,
            stderr=asyncio.subprocess.DEVNULL,
        )
        try:
            for _ in range(40):
                if rcop_sock.exists():
                    break
                await asyncio.sleep(0.1)
            assert rcop_sock.exists(), "resource-copd failed to bind socket"

            # Wait briefly for initial sample
            await asyncio.sleep(0.6)

            # Start disposable sleepi daemon with capacity provider
            cap_sock = root / "capacity"
            provider = Provider()
            async with await asyncio.start_unix_server(provider.serve, cap_sock):
                write_config(root, [service(root, name, cap_sock) for name in "AB"])
                sleepi_cfg.write_bytes((root / "sleepi.json").read_bytes())
                svc_a, svc_b = load_config(sleepi_cfg)
                async with daemon(root) as sleepi_proc:
                    await wait_state(svc_a, "asleep")
                    await wait_state(svc_b, "asleep")

                    # P11-S01: Matrix check
                    matrix_res = await asyncio.to_thread(
                        run_matrix,
                        binary,
                        rcop,
                        sleepi,
                        root,
                        home,
                        xdg_runtime,
                        journal_path,
                        sleepi_cfg,
                    )
                    print("P11-S01 matrix:", json.dumps(matrix_res))

                    # P11-S02: 100 passive reads with before/after equality
                    pass_bin = root / "pass-bin"
                    pass_bin.mkdir(exist_ok=True)
                    cmd_log = root / "passive-commands.log"
                    make_wrapper(pass_bin / "rcop", rcop, cmd_log)
                    make_wrapper(pass_bin / "sleepi", sleepi, cmd_log)
                    pass_env = {
                        "PATH": str(pass_bin),
                        "HOME": str(home),
                        "XDG_RUNTIME_DIR": str(xdg_runtime),
                        "XDG_STATE_HOME": str(home),
                        "TMPDIR": str(root),
                        "TERM": "xterm-256color",
                        "OPS_MAN_RCOP_MODE": "snapshot",
                    }

                    def capture_state() -> dict[str, object]:
                        snap = subprocess.run(
                            [str(rcop), "snapshot", "--json"],
                            env=pass_env,
                            capture_output=True,
                            text=True,
                            timeout=5,
                            check=True,
                        )
                        snap_doc = json.loads(snap.stdout)
                        return {
                            "lease_count": snap_doc["capacity"]["lease_count"],
                            "reserved_bytes": snap_doc["capacity"]["reserved_bytes"],
                            "journal_digest": digest_file(journal_path),
                            "sleepi_cfg_digest": digest_file(sleepi_cfg),
                            "sleepi_a_starts": action_count(root, "A", "start"),
                            "sleepi_b_starts": action_count(root, "B", "start"),
                            "provider_serial": provider.serial,
                        }

                    before = capture_state()
                    t0 = monotonic()
                    cmds = [
                        ["status", "--json"],
                        ["resources", "--json"],
                        ["services", "--json"],
                        ["doctor", "--json"],
                    ]
                    hist_env = dict(pass_env)
                    hist_env.pop("OPS_MAN_RCOP_MODE", None)
                    for idx in range(100):
                        use_env = pass_env if idx % 2 == 0 else hist_env
                        await asyncio.to_thread(
                            run_ops_man,
                            binary,
                            cmds[idx % len(cmds)],
                            use_env,
                            home,
                            (0, 3),
                        )
                    elapsed = monotonic() - t0
                    after = capture_state()
                    assert before == after, f"Passive read mutated state!\nbefore={before}\nafter={after}"
                    logged = set(cmd_log.read_text().splitlines())
                    assert logged <= {
                        "rcop snapshot --json",
                        "rcop incidents --history --last 10 --json",
                        "sleepi status",
                    }, logged
                    print(f"P11-S02 100 passive reads zero mutations ({elapsed:.2f}s)")

                    # Known-bad control: deliberate lease mutation detected
                    mutated = dict(after, lease_count=after["lease_count"] + 1)
                    try:
                        assert before == mutated
                    except AssertionError:
                        pass
                    else:
                        raise AssertionError("Known-bad control failed: lease mutation not detected")

                    # Known-bad control: uneligible cancel refused (exit 5, zero writes)
                    _, bad_cancel, _ = await asyncio.to_thread(
                        run_ops_man,
                        binary,
                        ["cancel", "--controls", "--confirm", "--id", "B", "--json"],
                        pass_env,
                        home,
                        5,
                    )
                    assert bad_cancel["data"]["dispatched"] is False, bad_cancel
                    assert before == capture_state()

                    # Known-bad control: separate approvals preserved (no --controls / --confirm)
                    proc_no_ctrl = subprocess.run(
                        [str(binary), "wake", "--id", "A", "--json"],
                        env=pass_env,
                        cwd=home,
                        capture_output=True,
                        text=True,
                        timeout=5,
                    )
                    assert proc_no_ctrl.returncode in (2, 5), proc_no_ctrl.returncode
                    assert before == capture_state()

                    # P04-S05 / P08-S07: Disposable Sleepi wake + eligible wait cancel
                    _, wake_a, _ = await asyncio.to_thread(
                        run_ops_man,
                        binary,
                        ["wake", "--controls", "--confirm", "--id", "A", "--json"],
                        pass_env,
                        home,
                        0,
                    )
                    assert wake_a["data"]["id"] == "A" and wake_a["data"]["result"] == "starting", wake_a
                    async def a_started() -> int:
                        return action_count(root, "A", "start")

                    assert await eventually(a_started) == 1
                    (root / "A-ready").touch()
                    await wait_state(svc_a, "ready")

                    # Trigger capacity pressure wait on B
                    provider.fault = "pressure"
                    _, wake_b, _ = await asyncio.to_thread(
                        run_ops_man,
                        binary,
                        ["wake", "--controls", "--confirm", "--id", "B", "--json"],
                        pass_env,
                        home,
                        0,
                    )
                    assert wake_b["data"]["id"] == "B"

                    async def b_cancellable() -> bool:
                        _, svcs, _ = await asyncio.to_thread(
                            run_ops_man,
                            binary,
                            ["services", "--json"],
                            pass_env,
                            home,
                            0,
                        )
                        by_id = {row["id"]: row for row in svcs["data"]["services"]}
                        b_row = by_id["B"]
                        return (
                            b_row.get("can_cancel") is True
                            and b_row.get("cancellation") == "supported"
                            and isinstance(b_row.get("generation"), int)
                            and isinstance(b_row.get("wait_id"), str)
                        )

                    assert await eventually(b_cancellable), "B never exposed cancellable pending_wait"

                    # Cancel eligible wait on B once
                    _, cancel_b, _ = await asyncio.to_thread(
                        run_ops_man,
                        binary,
                        ["cancel", "--controls", "--confirm", "--id", "B", "--json"],
                        pass_env,
                        home,
                        0,
                    )
                    assert cancel_b["data"]["id"] == "B" and cancel_b["data"]["dispatched"] is True, cancel_b
                    await wait_state(svc_b, "failed")
                    await wait_state(svc_a, "ready")
                    assert action_count(root, "A", "stop") == 0, "cancel stopped running sibling A!"
                    assert action_count(root, "B", "start") == 0, "cancelled wait B started!"

                    # Known-bad control: stale/vanished wait cancel refused (exit 5)
                    _, stale_cancel, _ = await asyncio.to_thread(
                        run_ops_man,
                        binary,
                        ["cancel", "--controls", "--confirm", "--id", "B", "--json"],
                        pass_env,
                        home,
                        5,
                    )
                    assert stale_cancel["data"]["dispatched"] is False, stale_cancel
                    print("P11/P08-S07 disposable wake and wait-cancel qualification passed")
                    assert sleepi_proc.returncode is None
        finally:
            if rcop_daemon.returncode is None:
                rcop_daemon.terminate()
                await rcop_daemon.wait()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", help="Path to ops-man binary")
    parser.add_argument("--rcop", help="Path to pinned rcop binary (or RCOP env)")
    parser.add_argument("--resource-copd", help="Path to pinned resource-copd binary (or RESOURCE_COPD env)")
    parser.add_argument("--sleepi", help="Path to pinned sleepi binary (or SLEEPI env)")
    parser.add_argument("--sleepi-src", help="Path to pinned sleepi source checkout (or SLEEPI_SRC env)")
    args = parser.parse_args()

    binary = Path(args.binary).resolve(strict=True)
    rcop = resolve_tool(args.rcop, "RCOP")
    resource_copd = resolve_tool(args.resource_copd, "RESOURCE_COPD")
    sleepi = resolve_tool(args.sleepi, "SLEEPI")
    sleepi_src = resolve_tool(args.sleepi_src, "SLEEPI_SRC")

    if not __debug__:
        raise SystemExit("Run python3 without -O so assertions remain enabled")

    asyncio.run(run_all(binary, rcop, resource_copd, sleepi, sleepi_src))


if __name__ == "__main__":
    main()
