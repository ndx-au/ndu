# M7 clean-install baseline

This reproduces the alpha.6 observations for [P28-S01](https://github.com/ndx-au/ndu/issues/149).
The earlier [suite](suite-trial.md), [Ops Mon](ops-mon-trial.md), [diagnostic comparison](comparison.md),
and [mesh](mesh-trial.md) trials provide the operator journeys and screen excerpts.

## Reproduce on Linux

The baseline uses the published `v0.1.0-alpha.6` Linux x86-64 release
(tag revision `baf2095dee92d016dd123f2501851d87c7366d04`) on Debian 13.
Run from the suite checkout with Python 3, curl and procps `top`.
Set `NDU_TRIAL_SCRATCH` to an approved temporary storage directory.
The isolated home, runtime and temp directory remain under your private job
directory. The script's output can be shared. Its raw PTY captures, installer
log, demo archive and config remain private in that directory.

```sh
job=$(mktemp -d "${NDU_TRIAL_SCRATCH:?Set the trial scratch directory}/job.XXXXXXXX")
mkdir -m 700 "$job/home" "$job/run"
env -i PATH="$job/home/.local/bin:/usr/bin:/bin" HOME="$job/home" \
  XDG_RUNTIME_DIR="$job/run" TMPDIR="$job" TMP="$job" TEMP="$job" \
  TERM=xterm-256color LC_ALL=C.UTF-8 python3 -uB scripts/m7-baseline.py "$job"
```

The script downloads the [release installer](https://github.com/ndx-au/ndu/releases/tag/v0.1.0-alpha.6),
checks the pinned SHA-256 and invokes
`sh "$job/install.sh" --version v0.1.0-alpha.6 --binaries-only --plain`.
The installer verifies the manifest and binaries and skips service setup.
`ndu version` identifies the suite release separately from NDU CLI 0.2.0.

| Operator step | Alpha.6 result |
| --- | --- |
| `ndu doctor` | Exit 0 and installation checks passed. Sleepi config missing, Sleepi and Resource Cop sockets absent. Installation health and provider readiness differ. |
| Bare `ops-mon`, Enter, `?`, Esc and `q` | The local card starts in Grid. The CPU rate shows `?` before the second sample makes it numeric. Enter focuses the host, and help describes navigation. The view provides aggregate readings. The earlier [comparison](comparison.md) shows the local attribution handoff to `top -d 1` for CPU and memory and `atop 1` for storage activity. |
| `rcop status`, `rcop processes --json`, `rcop incidents --history` and `rcop incidents --history --previous-boot` | Status reports the absent daemon. The process command still provides local process groups for memory attribution. Both history calls exit 1 without a usable incident history. |
| `ops-man resources`, `ops-man events`, and `ops-man tui --no-color` | Both CLI reads exit 4 with unavailable results in a fresh home. The TUI offers Diagnostics on `6`. |
| `ops-man tui --fixture demo --no-color` and `4` | The terminal shows `[REPLAY]` and `[READ-ONLY]` with synthetic workloads, including a compile workload. The screen has no demo or fixture label. The trial transcript records the source as `fixture:demo` from the actual command and rejects a matching record mislabeled as live. |
| `ops-man events --fixture demo --export --json`, then `ops-man events --replay incident.json --entity indexer` and `ops-man tui --replay incident.json --no-color` | The archive is events-only. The provider views still lack observations. Events include the synthetic indexer and retain ordering uncertainty in detail. |
| `sleepi status`, `sleepi init --guide`, and `sleepi init` | Status directs the operator to init. Init creates sample configuration, and the trial leaves the daemon stopped. |
| `sleepi --check`, `sleepi status`, `sleepi summary`, and `ops-man services` after init | The offline idle decision is defer. The configured service is still unreachable at runtime, the summary is empty and Ops Man retains the unreachable row. |

## Isolated transport

The binaries-only install starts with disabled mesh. The trial simulates the
optional persistent broker with `meshd run --persistent` and explicit
`--listen lo=127.0.0.1:0 --tailnet-directory LOOPBACK_ENDPOINT`. The directory
and advertised peer are local fixtures bound to IPv4 loopback. The trial
checks `meshd peers --json` for a route with validated telemetry and checks
the first summary from an owner-only subscription for `ops-mon.sample` and
the broker's TCP `next` response. It stops the broker with `meshd stop`
between cases. The two fixture cases additionally pass
`--fixture-dir "$job/fixtures"` with an `ops-mon.json` containing explicit CPU
data. The script checks each reading against the contents of the fixture file
supplied to the running broker. It records provenance in the trial transcript.
The alpha.6 wire frame carries the measurement without a provenance field.
The same assertion rejects a transcript with its provenance changed to live
and a measured zero substituted for missing data.

The Debian 13 run produced these first CPU observations after successful
discovery route validation:

| Broker input | Owner-only IPC | Loopback TCP |
| --- | --- | --- |
| Empty live provider | Unavailable | Unavailable |
| Explicit fixture containing `44.5` | 44.5% fixture CPU | 44.5% fixture CPU |
| Explicit fixture containing `0` | 0% fixture CPU | 0% fixture CPU |

All three negative controls were rejected. The operator's bare Ops Mon command
yielded live local measurements.
Alpha.6's broker with no producer input has no CPU measurement on either
transport. The fixture cases show a readable TCP measurement with fixture
provenance, independent of route validation. This evidence is local to Linux
and loopback. macOS, WSL, physical peers and real LAN and tailnet participation
have their own qualification.
