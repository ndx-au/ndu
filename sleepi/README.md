# Sleepi

Sleepi lets occasionally used HTTP services sleep between visits. A small Rust proxy keeps the same URL available and starts the application on explicit request. Applications can run as standalone processes or as an owned group of Docker Compose services.

Sleepi runs in the foreground and reads declarative JSON. It works without Docker, Resource Cop or an external reverse proxy. See [platform support](docs/platform-support.md) for tested environments. Debian has been verified. Live macOS, FreeBSD and WSL 2 qualification remains open.

## Install for the current user


Run from any directory as your normal user on Linux, WSL 2 or macOS (x86-64 or ARM64). You need curl, a POSIX shell and a SHA-256 utility. No GitHub login, Python, compiler or root access is required.

```sh
curl -fsSL https://raw.githubusercontent.com/ndx-au/ndu/main/install.sh | sh
```

The bootstrap verifies the native installer. The installer checks the signed release manifest and executable hashes before activation. To inspect the script first, read [install.sh](https://github.com/ndx-au/ndu/blob/main/install.sh). For binaries only, replace `| sh` with `| sh -s -- --binaries-only`. Add `$HOME/.local/bin` to PATH if necessary.

Use `ndu doctor` to check the installation. [Suite guide](../docs/ndx-dev-utils.md)

When upgrading a Python alpha, follow the
[migration and rollback guide](docs/native-alpha-migration.md) before
replacing the launcher. The Python source, historic wheel and legacy
installer support reference and rollback work. The old suite installer at
`ndx.au` resolves its previously pinned artifacts. Consult the
[NDU development channel](https://github.com/ndx-au/ndu#development) for suite
integration status.

## Try the bundled service

On a fresh user install, start the foreground daemon in one terminal. If `~/.sleepi/config.json` is missing, Sleepi creates the bundled loopback example and continues launching it. If you already have a configuration, review it first. Starting Sleepi applies the boot policy of every configured service.

```sh
~/.local/bin/sleepi
```

Open [the test front door](http://127.0.0.1:8080/). It should stay asleep until you click **Wake service** or request a wake from a second terminal as the same user.

```sh
export PATH="$HOME/.local/bin:$PATH"
sleepi status
sleepi wake test
sleepi status
```

Refresh the page when ready to see `Sleepi native demo service is awake!`. Leave it quiet and check `sleepi status` again. The demo uses a 30-second idle threshold and a ten-second minimum awake time. See `~/.sleepi/svc/test/AGENTS.md` for the expected start and stop counts.

## What visitors see

Visitors use the same URL whether the service is awake or asleep. While awake, Sleepi forwards requests to the application. While asleep, it serves a page with a wake button and an editable “Keep awake for at least” duration. The clock starts when the application is ready. Background clients can retry after someone wakes the service. The operator controls access to the front door, for example through Tailscale.

## Choose a first service

Start with a noncritical tool used interactively, such as a document converter with a visible queue. Follow the [setup assessment](docs/setup.md#check-eligibility-before-enabling-sleep) with teardown disabled. Check during an upload, after the client disconnects, while the worker runs and during a download. A quiet HTTP connection tells you nothing about queued work. Keep automatic sleep off if accepted jobs can arrive during teardown or an unattended caller cannot wait for a manual wake.

- For Docker Compose, use lifecycle commands and activity probes that cover the whole group. Existing configurations that call the [reference Python helper](share/user-kit/COMPOSE.md) need its original interpreter until those commands are migrated. Leave shared dependencies running.
- For several heavy applications, [optional startup admission](docs/configuration.md#optional-startup-capacity) on Linux can coordinate wakes with a compatible [Resource Cop v1 provider](docs/decisions/0011-startup-capacity.md). Admission is off by default. When enabled, an unavailable provider blocks startup. Resource pressure never authorizes shutdown.
- Use the [developer trial](docs/trials/p10/README.md) to compare resource use and wake latency. The [Debian field trial](PRD.md#debian-field-trial) evaluates Immich separately.

## Configure a service

1. Follow the [setup guide](docs/setup.md) or the installed instructions in `~/.sleepi/AGENTS.md`. Add each service to `~/.sleepi/config.json` with a listening address, upstream URL, lifecycle actions and readiness check. [Configuration format](docs/configuration.md)
2. Choose an idle probe that reflects real work. For a photo service, that might mean inspecting upload activity and background jobs through a command or querying an application endpoint. Either returns JSON such as `{"idle_seconds": 1200}`. An agent can help identify timestamps worth trusting.
3. Preview the decision with `sleepi --check`. Try it during a transfer and again when quiet. A failed probe keeps the service awake.
4. By default, Sleepi reads `~/.sleepi/config.json` from any working directory. Pass `--config PATH` for another file, including a legacy `./sleepi.json`. Sleepi reports missing explicit paths and invalid existing configurations before probes or listeners. To create the example before starting the daemon, run `sleepi init`. The offline report shows unknown runtime observations and any conditions that must be met before shutdown.
5. Run `sleepi` to serve the configured front doors in the foreground. Sleepi reconciles each service with its saved state and live probes. Set `--state-dir` to use a dedicated persistent directory. The system unit and `scripts/sleepi-system` pass `--config /etc/sleepi/config.json`. [Reference systemd deployment](docs/systemd/operations.md)

By default, 30 minutes of observed inactivity makes a service eligible for shutdown. Sleepi samples activity again before committing to a stop. By default, an unfinished HTTP transfer or an unexpired wake interval keeps the service running. The stop helper must also prevent new work from entering while it checks the queue and begins shutdown. If it cannot guarantee that, keep the service awake. [Service block and shutdown rules](PRD.md#proposed-service-block)

## Operate services

Run operator commands as the daemon user with the same configuration. Replace `SERVICE` with the configured service ID.

| Command | Behavior |
| --- | --- |
| `sleepi init [--guide]` | Create the validated loopback example under `~/.sleepi/` without overwriting edits, or print configuration/recovery guidance and the [wiki pointer](https://github.com/ndx-au/sleepi/wiki) (owned by Neon). |
| `sleepi status` | Read JSON operator snapshots, including pending wait identity and cancellation eligibility. Configured services remain visible as unreachable when there is no fresh daemon status. |
| `sleepi summary` | Read the versioned aggregate (`providers.sleepi`) and local configured rows (`services`). If any service lacks a fresh observation, the aggregate is unavailable. |
| `sleepi --check` | Preview shutdown decisions. If a fresh daemon observation is unavailable, it can run read-only activity probes and labels the decision as offline with a reason. |
| `sleepi wake SERVICE` | Request startup. Repeated requests during startup join the same attempt. Check status for readiness. |
| `sleepi cancel SERVICE` | Cancel a matching eligible capacity wait after revalidating identity and generation. A service that has started is left running. |
| `sleepi tui` | Open the interactive terminal overview. |
| `sleepi dashboard` | Serve the browser overview on loopback by default (`--listen HOST:PORT` to override). |

### Passive fleet observations

The native daemon exposes a mode-0600 Unix summary socket at
`${XDG_RUNTIME_DIR:-/tmp}/sleepi-<uid>/mesh-summary.sock` for the same-user
NDU broker. The socket returns only version 1 awake and asleep counts and their
age. The local `sleepi summary` command includes configured service rows for
operator use. Network participation follows NDU policy.

Use `sleepi --standalone` to keep the daemon's front doors and local operator
commands without exposing the broker summary endpoint. To disable that endpoint
persistently, set `"mesh": {"share": false}` in the configuration and restart
the daemon.

### SSH and browser access

Run `sleepi tui` over SSH to see every managed service, its current state, the reason for its sleep decision, and the remaining keep-awake time. Select a sleeping service to wake it. Opening or refreshing the overview leaves the services alone. A system install uses `sleepi-system tui`, which passes the absolute system config path.

For a browser overview, run `sleepi dashboard` as the daemon user and open `http://127.0.0.1:8765/`. The dashboard is optional. The [operator guide](docs/systemd/operations.md#open-the-operator-overview) explains how to reach it through SSH and diagnose a disconnected daemon.

## Development

Build the native executable with `cargo +1.97.1 build --locked --release --bin sleepi` and run checks with `cargo +1.97.1 test --locked`. The [exit report](full-auto-exit.md) records independent checks, optional integrations and outstanding field trials.

See the [product requirements](PRD.md). Contributors follow the [agent guide](AGENTS.md), [roadmap](ROADMAP.md), and [progress log specification](.progress/README.md).

The bundled dotProgress specification and optional agent integration come from upstream revision `64c6d08`. Its MIT notice covers those materials. [Progress specification](.progress/README.md) · [Upstream](https://github.com/ndx-au/dotProgress) · [License](.progress/LICENSE)
