# Ops Mon

Ops Mon is a read-only host dashboard for a terminal pane. Compare hosts in a grid or rotate through them one at a time. A single executable samples the local machine and existing SSH targets. It keeps readings in memory and exits with the dashboard. It needs no resident daemon, database, remote agent or companion application.

## NDX developer utilities · alpha

On macOS the local alpha reads CPU, memory, swap, disk, load and uptime. Memory availability estimates free plus inactive pages. Local Linux PSI and network counters are unavailable on macOS. SSH targets still require Linux.

Signed in to GitHub CLI as an active **ndx-au** member? Install all four tools from any directory on Linux, WSL 2 or macOS.

```sh
curl -fsSL https://ndx.au/ndx-dev-utils | sh
```

For development use the [NDU GitHub source](https://github.com/ndx-au/ndu#development). The website tracks published releases.

If the website endpoint is unavailable, use the identical release copy.

```sh
curl -fsSL https://github.com/ndx-au/sleepi/releases/download/v0.1.0-alpha.3/ndx-dev-utils.sh | sh
```

[ndx-dev-utils](https://github.com/ndx-au/ndu/blob/main/docs/ndx-dev-utils.md) checks membership and repository access before installing into `~/.local/bin`. Requires Python 3.11+ with venv and pip or uv. Resource Cop starts in observation mode. Review Sleepi's boot policies first because it can start or stop configured workloads. For binaries only, end the command with `| sh -s -- --no-services` instead of `| sh`.

Existing commands? Answer `y` to back them up and replace them. Press Enter to cancel. To approve replacement in advance, use `curl -fsSL https://ndx.au/ndx-dev-utils | sh -s -- --replace`.

Run `~/.local/bin/ndx-dev-utils --quiet` to refresh silently. Run `~/.local/bin/ndx-dev-utils -rm` to uninstall with confirmation. The standalone instructions below remain available.

## Install and start

Build from the repository root on Linux with a current stable Rust toolchain, Cargo and a system linker. Use an interactive terminal with procfs available. These commands install one file for your user.

```sh
cargo build --release --locked
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/ops-mon" "$HOME/.local/bin/ops-mon"
export PATH="$HOME/.local/bin:$PATH"
ops-mon
```

Bare launch shows this machine in an in-memory local-only profile with no network listeners, announcements, or remote control paths. Wait one refresh for CPU usage, then press **q** to quit. If your shell does not include `~/.local/bin` in its search path, use `"$HOME/.local/bin/ops-mon"` in new sessions. Use `--help` or `--version` for launch options and the build version, `--sample` to emit one versioned JSON local sample and exit, or `--mesh` to subscribe to a running user-scoped `meshd`. See the [Ops Mon wiki](https://github.com/ndx-au/ops-mon/wiki) for operator guides.

## Sample configured hosts without the dashboard

Run `ops-mon --sample-all --config FILE` for one JSON document containing the
local host and the profile's SSH hosts. The file uses the existing Ops Mon
profile v1 format. With no `--config` argument, Ops Mon reads
`${XDG_CONFIG_HOME:-$HOME/.config}/ndu/hosts.json` when present and samples
only the local host when that file is absent. Invalid files and missing
explicit paths fail before collection.

The first local host and the first entry for each SSH alias determine their
collection settings. If the profile has no local host, Ops Mon adds one.
Hosts appear in profile order after deduplication, with an added local host
first. Existing OpenSSH host-key and authentication settings apply. Each host
has at most two polls inside its profile timeout, and at most four hosts can
be in flight at once. This command uses no mesh subscription or persistent
SSH master.

The document includes `version`, `collected_at_unix_ms` and a `hosts` array.
Each host carries its ID, label, source (`local` or `ssh`), SSH alias when
applicable, outcome (`ok`, `timeout` or `error`), freshness (`fresh`,
`stale` or `unavailable`), and `sampled_at_unix_ms`. The nested `sample`
uses the same versioned metric fields as `--sample`, including `age_ms` and
availability markers. A host with no sample reports null for both its sample
and sample time. When the second poll fails, the first observation remains
available and the failed outcome is explicit. CPU and network rates require
two usable observations.

| Exit | Meaning |
| ---: | --- |
| 0 | Every selected host completed both polls with fresh data |
| 2 | Invalid arguments or profile, or the snapshot could not be emitted |
| 3 | At least one fresh sample with another stale result or failed poll |
| 4 | No fresh samples |

`--sample-all` cannot be combined with `--sample`, `--check`, or `--mesh`.
The existing local-only `--sample` mode keeps its original behavior.

## Choose a profile

From the checkout, try two views of your machine with no SSH traffic.

```sh
ops-mon --check --config examples/panes.json
ops-mon --config examples/panes.json
```

Press **s** to rotate, **Space** to pause and **g** to compare again. Both panes keep sampling. Choose one JSON file per process and relaunch to change files. The executable neither rewrites the file nor saves runtime preferences. It never adds hosts from other profiles.

| Profile | What it shows |
| --- | --- |
| [Local](examples/local.json) | The current machine with default metrics and a custom title |
| [Two local views](examples/panes.json) | CPU and memory beside network rates on the same machine |
| [Herdr](examples/herdr.json) | A four-host grid with at most two columns, per-host metrics and thresholds |
| [Moshi](examples/moshi.json) | A monochrome, borderless three-host slideshow rotating every eight seconds |

The SSH aliases are fictional. Copy a profile and replace them with trusted aliases that already work without a password prompt. Use a terminal on the Linux machine running Ops Mon. In a mobile client, connect to that machine and launch the dashboard there. For reconnects, use an existing persistent terminal session.

```sh
ops-mon --check --config examples/herdr.json
ops-mon --check --config examples/moshi.json
```

These checks run offline. For exact fields, defaults, SSH requirements and troubleshooting, see the [profile guide](docs/configuration.md) and [JSON Schema](schema/profile-v1.json).

## Keyboard

| Key | Action |
| --- | --- |
| `h` / `l` or Left / Right | Previous / next host, wrapping across pages |
| `j` / `k` or Down / Up | Scroll the selected host's metrics down / up |
| `g` / `s` | Grid / slideshow |
| Space | Pause or resume automatic slides |
| Enter | Focus the selected host, or return to the previous view |
| Esc | Close help or leave focus |
| `b` / `f` | Toggle bars / footer |
| `?` | Open or close help |
| `q` or Ctrl+C | Quit and restore the terminal |

Focus and help suspend rotation. Manual navigation starts a full slide interval. Resize freely. The grid paginates in profile order and keeps the selected host, marked with `>`. On a narrow screen, put important metrics first. A row range indicates more readings. Below 24 columns or eight rows, resize or quit. For basic terminals choose `"glyphs": "ascii"` and `"theme": "mono"`, or set `NO_COLOR=1` for monochrome.

## Terminal compatibility

Herdr 0.8.2 passed the split-pane trial down to 40×12. The dashboard also passed a 32×16 portrait PTY trial and a persistent session reconnect over Linux loopback SSH. Physical Moshi qualification remains open. See the [client measurements and phone checklist](docs/clients.md).

See the [ten-minute release measurements](docs/performance.md) for dashboard CPU and memory, input latency, terminal traffic and collector costs.

## Opt-in mesh

A bare launch opens no mesh connections. Pass `--mesh` or set `"mesh": true` in a profile to subscribe with `ops-mon.sample` to a running NDU daemon at `$XDG_RUNTIME_DIR/ndu/meshd.sock`. The runtime and socket must belong to the current user. Ops Mon opens no listeners or discovery sockets. Run meshd separately.

- Mesh peers append after your configured local and SSH hosts in profile order and never fall back to SSH or accept remote control paths.
- When `meshd` is unavailable, `ops-mon --mesh` surfaces the reason in the title bar and continues monitoring your configured local and SSH hosts.
- Subscription loss appears in the title bar and the viewer reconnects with bounded backoff. The grid and slideshow show available provider fields and retain their original age.
- Quitting closes that viewer’s observer stream. Other viewers keep their subscriptions. `--sample` remains a standalone local diagnostic.

## Remove

Quit each running instance, then remove the executable you installed.

```sh
rm "$HOME/.local/bin/ops-mon"
```

Keep or remove your own profiles separately. Ops Mon installs no services. For interactive operations, [Ops Man](https://github.com/ndx-au/ops-man) is a separate project.

## Development

Read the [requirements](PRD.md), [roadmap](ROADMAP.md) and [agent workflow](AGENTS.md). Record session history in [dotProgress](.progress/README.md).

## License and attribution

[MIT](LICENSE). The bundled dotProgress specification and optional agent integration come from [upstream revision 64c6d08](https://github.com/ndx-au/dotProgress/tree/64c6d08a2dcc81d56f218dab9b0f9c55d0227bcc). Their [MIT notice](.progress/LICENSE) covers those materials.
