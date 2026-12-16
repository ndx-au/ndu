"""Run with the pinned Sleepi test package on PYTHONPATH in a disposable venv."""
import asyncio
import json
import os
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

from sleepi.config import load_config
from sleepi.operator import operator_wake
from tests.daemon_support import action_count, daemon
from tests.startup_provider import Provider
from tests.support import CLI, write_config
from tests.test_admission import service
from tests.test_operator import wait_state
from tests.wake_support import WakeFixture, wake_fixture
from unittest.mock import patch


async def check(root, binary):
    home = root / "home"
    config = home / ".sleepi/config.json"
    config.parent.mkdir(parents=True)
    log = root / "commands"
    executable = root / "sleepi"
    executable.write_text(
        "#!/bin/sh\necho \"$*\" >> \"$COMMAND_LOG\"\n"
        "[ \"$#\" = 1 ] && [ \"$1\" = status ] || exit 88\n"
        "exec \"$CLIENT\" status\n"
    )
    executable.chmod(0o700)
    os.environ.update(HOME=str(home), XDG_RUNTIME_DIR=str(root))
    env = dict(os.environ, PATH=str(root), CLIENT=str(CLI), COMMAND_LOG=str(log))

    async def read():
        proc = await asyncio.create_subprocess_exec(
            *([binary, "services", "--json"] if binary else [executable, "status"]),
            cwd=home, env=env, stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE,
        )
        try:
            out, _ = await asyncio.wait_for(proc.communicate(), 5)
        finally:
            if proc.returncode is None:
                proc.kill()
                await proc.wait()
        if not binary and proc.returncode:
            return {}
        report = json.loads(out)
        rows = report["data"].get("services", []) if binary else report
        return {r["id"]: r["state"] for r in rows}

    assert not await read() and not config.exists()
    traffic = []
    upstream = WakeFixture.app_b

    async def track(self, request):
        traffic.append(request.path)
        return await upstream(self, request)

    with patch.object(WakeFixture, "app_b", track):
        await check_services(config, log, traffic, read)
    await check_capacity(root, config, read)


async def check_services(config, log, traffic, read):
    async with wake_fixture() as f:
        config.write_bytes((f.root / "sleepi.json").read_bytes())
        a, b = load_config(config)
        await wait_state(b, "ready")

        def counters():
            return (f.counts(), list(f.app_requests), list(traffic), config.read_bytes(),
                    config.stat().st_mtime_ns,
                    [v for v in log.read_text().splitlines() if v != "status"])

        def passive():
            assert counters() == before, "passive read changed counters"

        before = counters()
        start = len(log.read_text().splitlines())
        for _ in range(100):
            assert await read() == {"A": "asleep", "B": "ready"}
            passive()
        assert len(log.read_text().splitlines()) - start == 100
        with log.open("a") as stream:
            stream.write("wake A\n")
        try:
            passive()
        except AssertionError:
            print("100 reads stable, injected wake detected")
        else:
            raise AssertionError("missed injected wake")
        # Only the upstream test fixture is manipulated, outside the read window.
        await operator_wake(a, 10)
        await f.wait_starts(1)
        f.release_start(7)
        await wait_state(a, "failed")
        assert (await read())["A"] == "failed"
    assert await read() == {"A": "unreachable", "B": "unreachable"}
    print("absent configuration, ready, asleep, failed and unreachable verified")


async def check_capacity(root, config, read):
    socket = root / "capacity"
    provider = Provider()
    provider.fault = "pressure"
    async with await asyncio.start_unix_server(provider.serve, socket):
        entry = service(root, "C", socket)
        write_config(root, [entry])
        config.write_bytes((root / "sleepi.json").read_bytes())
        c, = load_config(config)
        async with daemon(root):
            await wait_state(c, "asleep")
            for _ in range(100):
                assert await read() == {"C": "asleep"} and not provider.trace
                assert action_count(root, "C") == 0
            print("100 admission-enabled reads with zero provider requests")
            await operator_wake(c, 10)
            await wait_state(c, "starting")
            assert await read() == {"C": "starting"}
            assert not provider.holder and action_count(root, "C") == 0
            assert any(r.get("reason") == "memory_pressure" for _, _, r in provider.trace)
            print("capacity deferral exposed as starting, no lease or start")


if __name__ == "__main__":
    if not __debug__ or sys.prefix == sys.base_prefix or not CLI.is_file():
        raise SystemExit("Use a disposable Sleepi venv with assertions enabled")
    with TemporaryDirectory() as folder:
        asyncio.run(check(Path(folder), Path(sys.argv[1]).resolve() if sys.argv[1:] else None))
