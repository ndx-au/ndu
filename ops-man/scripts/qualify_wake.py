"""Exercise installed Sleepi from the pinned venv with its own disposable tests."""
import asyncio
import json
import os
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

from sleepi.config import load_config
from tests.daemon_support import action_count, daemon, eventually
from tests.startup_provider import Provider
from tests.support import CLI, write_config
from tests.test_admission import service
from tests.test_operator import wait_state


def verify(trace, grants, pressure):
    assert trace == ["status", "status", "wake A", "status"], trace
    assert grants == (0 if pressure else 1)


async def check(root, binary, pressure):
    home = root / "home"
    config = home / ".sleepi/config.json"
    config.parent.mkdir(parents=True)
    log = root / "commands"
    executable = root / "sleepi"
    executable.write_text(
        "#!/bin/sh\necho \"$*\" >> \"$COMMAND_LOG\"\n"
        'case "$*" in "status"|"wake A") exec "$CLIENT" "$@" ;; *) exit 88 ;; esac\n'
    )
    executable.chmod(0o700)
    os.environ.update(HOME=str(home), XDG_RUNTIME_DIR=str(root))
    env = dict(os.environ, PATH=str(root), CLIENT=str(CLI), COMMAND_LOG=str(log))

    async def invoke(verb, code):
        proc = await asyncio.create_subprocess_exec(
            binary, verb, "--controls", "--confirm", "--id", "A", "--json",
            cwd=home, env=env, stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE,
        )
        try:
            out, err = await asyncio.wait_for(proc.communicate(), 8)
        finally:
            if proc.returncode is None:
                proc.kill()
                await proc.wait()
        report = json.loads(out)
        assert proc.returncode == code and not err, report
        return report["data"]

    socket = root / "capacity"
    provider = Provider()
    if pressure:
        provider.fault = "pressure"
    async with await asyncio.start_unix_server(provider.serve, socket):
        write_config(root, [service(root, name, socket) for name in "AB"])
        config.write_bytes((root / "sleepi.json").read_bytes())
        a, b = load_config(config)
        async with daemon(root) as process:
            await wait_state(a, "asleep")
            await wait_state(b, "asleep")
            data = await invoke("wake", 0)
            assert data["id"] == "A" and data["result"] == "starting", data
            await wait_state(a, "starting")

            async def started():
                return action_count(root, "A")

            if pressure:
                assert not provider.holder and not await started()
                assert any(r.get("reason") == "memory_pressure" for _, _, r in provider.trace)
            else:
                assert await eventually(started) == 1
                (root / "A-ready").touch()
                await wait_state(a, "ready")
            commands = log.read_text().splitlines()
            # Sleepi may refresh its existing ticket. Count distinct leases.
            grants = len({r["request_id"] for _, _, r in provider.trace
                          if r["status"] == "granted"})
            assert {pid for pid, _ in provider.tickets.values()} == {process.pid}
            verify(commands, grants, pressure)
            assert provider.serial == 1
            for trace, total in [(commands + ["wake A"], grants),
                                 ([*commands[:2], "wake B", "status"], grants),
                                 (commands, grants + 1)]:
                try:
                    verify(trace, total, pressure)
                except AssertionError:
                    pass
                else:
                    raise AssertionError("Missed duplicate, redirected wake or extra lease")
            assert (await invoke("cancel", 5))["result"] == "rejected"
            assert log.read_text().splitlines() == commands + ["status"]
            assert await started() == (0 if pressure else 1)
            assert action_count(root, "B") == 0
            for name in "AB":
                assert action_count(root, name, "stop") == 0
            await wait_state(b, "asleep")
            print("PASS", "pressure" if pressure else "available",
                  "one wake, one ticket,", grants, "grants, zero cancel or stop")


if __name__ == "__main__":
    if not __debug__ or sys.prefix == sys.base_prefix or not CLI.is_file():
        raise SystemExit("Use a disposable Sleepi venv with assertions enabled")
    for pressure in (False, True):
        with TemporaryDirectory() as folder:
            asyncio.run(check(Path(folder), Path(sys.argv[1]).resolve(strict=True), pressure))
