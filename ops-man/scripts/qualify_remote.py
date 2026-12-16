"""Run inside an isolated network with loopback only. No production SSH configuration."""
import asyncio
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory

import asyncssh
from check_remote import cli, distinct, journey, rejects


class TestServer(asyncssh.SSHServer):
    # The only accepted requests are the two fixed read commands below, in a
    # private network namespace. No account, agent or user key is consulted.
    def begin_auth(self, username):
        return False


def unchanged(root):
    return [(p.name, p.stat().st_mtime_ns, hashlib.sha256(p.read_bytes()).digest())
            for p in sorted(root.rglob("*")) if p.is_file()]


class Target:
    def __init__(self, root, host, state, binary):
        self.root = root / host
        self.root.mkdir()
        self.host = host
        self.access = []
        self.port = 0
        self.key = asyncssh.generate_private_key("ssh-ed25519")
        self.log = root / f"{host}.log"
        self.log.touch()
        shutil.copy2(binary, self.root / "ops-man")
        sleepi = self.root / "sleepi"
        row = dict(id="cache", state=state, min_awake_seconds=0, reason="Idle" if state=="asleep" else "Active",
                   can_wake=False, freshness="live")
        # Use the kernel monotonic clock in the remote process. The fixture
        # never acts on a request, including deliberately injected commands.
        sleepi.write_text("""#!/bin/sh
echo "$*" >> /audit
[ "$*" = status ] || exit 1
read uptime ignored < /proc/uptime
ns=${uptime%.*}${uptime#*.}0000000
""" + """printf '[%s,"observed_ns":%s}]\\n' """ + shlex.quote(json.dumps(row)[:-1]) + ' "$ns"\n')
        sleepi.chmod(0o700)
        self.before = unchanged(self.root)
        self.launcher = ["bwrap", "--unshare-all", "--die-with-parent", "--new-session",
                         "--clearenv", "--setenv", "HOME", "/operator", "--setenv", "PATH", "/operator",
                         "--ro-bind", str(self.root), "/operator", "--bind", str(self.log), "/audit",
                         "--chdir", "/operator", "--dev", "/dev", "--proc", "/proc", "--hostname", host,
                         "--ro-bind", "/bin/sh", "/bin/sh"]
        libs = subprocess.check_output(["ldd", str(binary), "/bin/sh"], text=True)
        for lib in sorted(set(re.findall(r"(/[^\s]+) \(0x", libs))):
            self.launcher.extend(["--ro-bind", lib, lib])

    async def handle(self, channel):
        self.access.append(channel.command)
        if channel.command not in ["ops-man status --json", "ops-man services --json"]:
            channel.exit(1)
            return
        process = await asyncio.create_subprocess_exec(*self.launcher, *channel.command.split(),
                                                       stdout=asyncio.subprocess.PIPE)
        out, _ = await process.communicate()
        channel.stdout.write(out.decode())
        channel.exit(process.returncode)

    async def start(self):
        self.server = await asyncssh.create_server(
            TestServer, "127.0.0.1", self.port, server_host_keys=[self.key], process_factory=self.handle)
        self.port = self.server.get_port()

    async def stop(self):
        self.server.close()
        await self.server.wait_closed()

    def config(self):
        return f"Host {self.host}\n HostName 127.0.0.1\n Port {self.port}\n"

    def verify(self):
        assert self.access and unchanged(self.root)==self.before
        assert set(self.access)=={"ops-man services --json", "ops-man status --json"}
        assert self.log.read_text().splitlines()==["status"]*len(self.access)


async def exercise(root, binary):
    east = Target(root, "east", "asleep", binary)
    west = Target(root, "west", "ready", binary)
    await east.start()
    await west.start()
    try:
        known = root / "known_hosts"
        known.write_text("".join(f"[127.0.0.1]:{t.port} "+t.key.export_public_key().decode()
                                 for t in [east,west]))
        cfg = root / "config"
        cfg.write_text("Host *\n User test\n UserKnownHostsFile "+str(known)+
                       "\n GlobalKnownHostsFile /dev/null\n IdentitiesOnly yes\n IdentityFile none\n"
                       " IdentityAgent none\n"+east.config()+west.config())
        wrapper = root / "ssh"
        wrapper.write_text("#!/bin/sh\nexec /usr/bin/ssh -F " + shlex.quote(str(cfg)) + ' "$@"\n')
        wrapper.chmod(0o700)
        baseline = [p.read_bytes() for p in (cfg,known)]
        env = dict(HOME=str(root), PATH=str(root), TMPDIR=str(root), TMP=str(root), TEMP=str(root))
        loop = asyncio.get_running_loop()

        def queries():
            def read(alias, code=0):
                return cli(binary,env,code,"services","--host",alias,"--id","cache")
            rows = [read(h)["data"]["services"][0] for h in ("east","west")]
            distinct(rows)
            assert [r["state"] for r in rows]==["asleep","ready"]
            rejects("unscoped join", distinct, [dict(r,host="local") for r in rows])
            def stop():
                asyncio.run_coroutine_threadsafe(east.stop(),loop).result(5)
            def start():
                asyncio.run_coroutine_threadsafe(east.start(),loop).result(5)
            stop()
            assert read("east",4)["errors"][0]["source"]=="ssh"
            assert read("west")["data"]["clock_uncertain"]
            assert cli(binary,env,4,"status")["host"]=="local"
            start()
            assert read("east")["data"]["services"][0]["state"]=="asleep"
            for size in [(80,24),(120,40)]:
                journey(binary,env,size,stop,start)

        await asyncio.to_thread(queries)
        assert baseline==[p.read_bytes() for p in (cfg,known)]
        for target in (east,west):
            target.verify()
            with target.log.open("a") as log:
                log.write("wake cache\n")
            rejects("unexpected provider write",target.verify)
            print(target.host,len(target.access),"read-only invocations passed")
    finally:
        await east.stop()
        await west.stop()


if __name__=="__main__":
    if not __debug__ or {dev for _,dev in socket.if_nameindex()}!={"lo"}:
        raise SystemExit("Use a private loopback-only network and enable assertions")
    with TemporaryDirectory() as folder:
        asyncio.run(exercise(Path(folder), Path(sys.argv[1]).resolve(strict=True)))
