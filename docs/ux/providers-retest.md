# Installed provider retest

Pass 1 tested signed source revision `4ab1f27` on Linux x86-64 with Rust 1.97.1. The offline, unoptimized Linux binaries were installed into two private homes through the NDU installer with `--binaries-only`, an offline manifest signed by a disposable Ed25519 key, and verified SHA-256 digests. Both brokers ran in a disposable network namespace with loopback as its sole interface. A local test directory supplied peer advertisements for the two real brokers. Resource Cop ran with its governor disabled. Sleepi used a disposable service and runtime directory.

## Resource Cop offline history

The installed `rcop incidents --history --json --incidents-dir STORE` reported these results with the daemon absent. The command included the effective ring path on every result. Readable stores retained their SHA-256 digest and the absent store remained absent.

| Store | Exit | JSON status |
| --- | --- | --- |
| Absent | 0 | `no_recorded_data` |
| Empty | 0 | `no_recorded_data` |
| Corrupt | 1 | `corrupt` |
| Owner file with mode 000 under an unprivileged UID | 1 | `permission_denied` |
| Four records across three boots, with `--previous-boot --proc-root TEST_PROC` | 0 | `available`, previous boot sequences `[3, 2]` |

The checks rejected a corrupt store collapsed into a first-use result and rejected the unfiltered multi-boot result through the same previous-boot assertion. [Resource Cop P20-S01](https://github.com/ndx-au/ndu/issues/153)

## Resource Cop process rankings

In a disposable PID namespace, a CPU loop and an idle worker with a 96 MiB allocation ranked first under their respective metrics. Independent elapsed Linux counters yielded 99.4% and 0.0% of one logical CPU. The installed command reported 99.7% CPU for the busy worker. The memory ranking reported 109,477,888 bytes for the allocation worker, equal to its Linux RSS plus swap. The CLI rejected `--top 0`, returned one and two groups for the tested limits, and retained null CPU when sampling was disabled. The Linux identity-matching unit test passed.

The installed `rcop processes --rank cpu --top 1` emitted a 116-column header and a 313-column data row on an 80-column PTY. The test command contained a newline and a long argument. The CLI sanitized the newline, but the row still wrapped. [Resource Cop P19-S01](https://github.com/ndx-au/ndu/issues/151) [Resource Cop P19-S02](https://github.com/ndx-au/ndu/issues/152)

A targeted offline build and Clippy check passed at signed revision `bdd7471`. Reinstalling its Resource Cop binary and repeating the same PTY test produced widths of 47, 53 and 80 columns, with one data row ending in an ellipsis. Captured piped output retained the full command. Two idle processes with tied 0% CPU kept deterministic key order. The rerun repeated CPU ranking, memory ranking, invalid limits and unavailable CPU. [Resource Cop P19-S01](https://github.com/ndx-au/ndu/issues/151)

## Live broker and provider paths

Run the installed commands with separate mode-0700 homes and runtime directories under a private job. Bring up only loopback inside the disposable network namespace.

```sh
meshd run --persistent --listen lo=127.0.0.1:0 --tailnet-directory "$TEST_DIRECTORY"
resource-copd --disable-governor --incidents-dir "$INCIDENT_STORE" --sample-interval-ms 1000
sleepi --state-dir "$SERVICE_STATE"
ops-mon --sample
meshd status --json
meshd peers --json
```

Start the first command in each isolated home. Use the last two commands to find the loopback listener and discovery state. Send `next\n` to the origin listener and subscribe to both owner-scoped Unix sockets with protocol version 1 and the `ops-mon.sample` and `ops-man.inspect` capabilities. The origin home runs the providers and the receiving home consumes their relay. The service config uses a disposable loopback endpoint and an absent probe that confirms that the upstream is down.

Two installed brokers exchanged fixture-free summaries over IPv4 loopback. The origin used the installed Ops Mon executable, the normal owner-scoped Resource Cop socket and the native Sleepi passive socket. A separate reader observed the origin Unix socket, its TCP endpoint and the receiving broker's Unix socket. A sequence-1 sample contained Ops Mon CPU and available memory, Resource Cop normal pressure and Sleepi's zero awake and one asleep counts. Corresponding origin-to-receiver ages rose from 1 to 63 ms for Ops Mon, 367 to 429 ms for Resource Cop and 436 to 498 ms for Sleepi in one run. The TCP frame contained only the public aggregate fields.

The local Ops Mon executable reported 37.87% CPU against 37.25% from independent `/proc/stat` deltas spanning the command. The remote CPU moved from 45.68% to 51.74% during a controlled CPU loop and 256 MiB allocation. Remote available memory was within 4.82 MiB of the independent `MemAvailable` reading at receipt. The local CPU comparison and remote memory comparison cover different sample windows. The remote CPU increase has no independently matched time window or load-and-release series, so the integrated tolerance gate remains open.

Sleepi `--check` reported offline policy evidence while local status, summary and Ops Man retained the configured unreachable row. Starting the native runtime produced a reachable asleep service and measured zero awake. The Sleepi aggregate disappeared on shutdown and returned on restart. Resource Cop's last published normal-pressure sample expired after 60.11 seconds while Ops Mon continued. Running Resource Cop standalone kept the passive local snapshot available without restoring its broker row. Restarting automatic publication restored the row. Both broker sockets were removed and the processes stopped in 4 and 9 ms.

A separate loopback control advertised a peer with an empty provider set and another that repeatedly sent the same valid sequence containing measured zero. The empty peer validated discovery without a measurement. The observer suppressed duplicate sequences and a second subscriber saw the same zero age across the stale threshold, from 14,429 to 29,171 ms. The broker rejected a synthetic private field and an unsupported network major, and Ops Man rejected a mesh wake invocation. The separate broker integration suite passed 12 tests for owner scopes, ingress replay and rejection, slow-reader and lifecycle checks. Two dedicated namespace tests were outside that invocation.

Remaining acceptance evidence includes full remote CPU window alignment, warmup and disabled-producer controls, real viewer coverage under backpressure, cancellation during a deliberately held Sleepi read, consent withdrawal during live provider use, and the component-specific launch, pressure, capability and parity cases. [P29 gate](https://github.com/ndx-au/ndu/issues/173)
