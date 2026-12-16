# Ops Mon

Ops Mon is a read-only host dashboard for a terminal pane. Compare hosts in a grid or rotate through them one at a time. A single executable samples the local machine and existing SSH targets. It keeps readings in memory and exits with the dashboard. It needs no resident daemon, database, remote agent or companion application.

## NDX developer utilities · alpha

On macOS the local alpha reads CPU, memory, swap, disk, load and uptime. Memory availability estimates free plus inactive pages. Local Linux PSI and network counters are unavailable on macOS. SSH targets still require Linux.


Run from any directory as your normal user on Linux, WSL 2 or macOS (x86-64 or ARM64). You need curl, a POSIX shell and a SHA-256 utility. No GitHub login, Python, compiler or root access is required.

```sh
curl -fsSL https://raw.githubusercontent.com/ndx-au/ndu/main/install.sh | sh
```

The bootstrap verifies the native installer. The installer checks the signed release manifest and executable hashes before activation. To inspect the script first, read [install.sh](https://github.com/ndx-au/ndu/blob/main/install.sh). For binaries only, replace `| sh` with `| sh -s -- --binaries-only`. Add `$HOME/.local/bin` to PATH if necessary.

Use `ndu doctor` to check the installation. [Suite guide](../docs/ndx-dev-utils.md)


## Install and start

Build from the repository root on Linux with a current stable Rust toolchain, Cargo and a system linker. Use an interactive terminal with procfs available. These commands install one file for your user.

```sh
cargo build --release --locked
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/ops-mon" "$HOME/.local/bin/ops-mon"
export PATH="$HOME/.local/bin:$PATH"
ops-mon
```

Bare launch opens local diagnostics while Ops Mon looks for live peers. Wait one refresh for CPU usage, then press **q** to quit. If your shell does not include `~/.local/bin` in its search path, use `"$HOME/.local/bin/ops-mon"` in new sessions. Use `--help` for launch options, `--version` for the build version or `--sample` for one versioned JSON local sample. See the [Ops Mon wiki](https://github.com/ndx-au/ops-mon/wiki) for operator guides.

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

`--sample-all` is a separate entry point from `--sample`, `--check`, `--mesh` and `--standalone`.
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

## Local diagnostics and mesh

Ops Mon opens local diagnostics, reads a permitted owner-scoped `meshd` when available and leaves a stopped broker alone. The broker applies NDU LAN and tailnet permissions. Ops Mon uses the local Unix socket at `$XDG_RUNTIME_DIR/ndu/meshd.sock`; when the runtime variable is unset it uses `$HOME/.local/state/ndu/run` as its private runtime. `--mesh` explicitly selects the same interactive behavior. `--standalone` opens diagnostics without contacting the broker. A profile's `"mesh": false`, `NDU_MESH_DISABLED=1` or the presence of `${XDG_CONFIG_HOME:-$HOME/.config}/ndu/mesh-disabled` also suppresses mesh use. Offline validation and single-shot JSON collection are independent of the broker.

- Start with **1** for the overview. Use **2** to find a PID and its CPU or resident memory usage, **3** to inspect cores, **4** to compare device activity with mount capacity, and **5** for network rates. Use **6** for the recent in-memory history. In Processes, **m** switches the sort metric and **i** shows available process I/O counters.
- Read the sample age and the trend window before attributing a resource spike. Warmup means the collector needs another valid interval. Restricted counters, unsupported observations and gaps have their own labels. Use the Devices tab to compare block-device traffic with I/O pressure and occupied mount capacity.
- A bare launch opens the fleet grid when a remote peer reports fresh CPU or available memory. **d** keeps local diagnostics open. **g** returns to the grid and **s** opens slideshow. Press **a** to resume automatic view switching. The automatic view returns to diagnostics if live peers or the broker disappear.
- In the fleet, use **Left/Right** or **BackTab/l** to select a host and **Enter** to inspect it. **Esc** returns to the previous view. **o** cycles grid sort through profile order, I/O pressure, CPU, available memory, connection state and name. **Space** pauses or resumes multi-host slideshow rotation while collection continues.
- On a narrow terminal, use **1–6** or **Tab** to navigate local sections and **j/k** when a section scrolls. Press **?** for mode-specific help and **q** to quit. Closing a viewer releases its observer connection.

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

Press **h** or **H** for hints, **p** for pressure pinning and **/** to filter the fleet grid. **Esc** clears the filter. Both hints and pinning start enabled. See [pressure diagnosis](../docs/pressure-console.md).
