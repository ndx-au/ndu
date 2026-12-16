# Agent contract

Run `ops-man capabilities --json` for commands and source capabilities. Use `doctor --json` to inspect failures. Each JSON invocation emits one [v1 report](schema-v1.json) to stdout with all human diagnostics kept off stdout. Check `schema_version` before using data. Reject other majors and ignore additional fields. Operator documentation is maintained on the [Ops Man wiki](https://github.com/ndx-au/ops-man/wiki).

| Exit | Outcome | Meaning |
| --- | --- | --- |
| 0 | ok | Successful read, preview or acknowledged action |
| 2 | invalid | Fix invocation |
| 3 | partial | Incomplete or old data, inspect source state |
| 4 | unavailable | No usable source for this read |
| 5 | refused, failed, indeterminate | [Service action](actions.md) did not complete reliably. Never retry blindly |

The report's host scopes every source and entity ID. Select an exact ID with `--id` on services, workloads or events. Empty lists are successful observations with no matches. Missing keys and nulls are unknown. Resource Cop (`rcop`) owns resources and workloads. Sleepi owns services. Events identify their own source. Collection and observation timestamps are Unix milliseconds. Byte fields end in `_bytes`. Source state distinguishes stale readings from failed acquisition. A command focused on one provider can succeed despite an unrelated error.

Review [discovery](examples/capabilities.json), [full](examples/demo.json) and [partial](examples/partial.json) fixture responses, a [diagnostic with no installed providers](examples/doctor.json) and an [invalid request](examples/invalid.json). The examples use a fixed collection time. Always inspect source state, even on a successful diagnostic.

## Provider compatibility

Source contracts are listed below. Runtime evidence and limits are tracked separately under Provider checks.

| Source revision | Observed contract | Gaps and proposed upstream work |
| --- | --- | --- |
| [Resource Cop](https://github.com/ndx-au/resource-cop/tree/4ae8b694c0fcb1e5c323898613f685f1b7076241) | `rcop snapshot --json` (`OPS_MAN_RCOP_MODE=snapshot` or `OPS_MAN_RCOP_SNAPSHOT`) emits passive `SnapshotDocument` v1 (`availability`, `freshness`, `pressure`, `capacity`, `admission`, `journal` with `capacity: 256` / `truncated`). `rcop incidents --history --last 10 --json` reads offline history. P11-S01/P11-S02 pinned-binary matrix & 100-read zero-mutation passivity verified. | `rcop snapshot --json` requires a running `resource-copd`; offline/unsupported/denied inputs remain `unavailable`/`unsupported`/`denied` with zero coercion. Packaged 10-min R7 (`#39`) and isolated SSH (`#23`) gates remain separate. |
| [Sleepi](https://github.com/ndx-au/sleepi/tree/1ea38d47b99859a48dff34ad5a9923eff7c084ba) | `sleepi status` emits `local-status-v1` (`schema: 1`) with nested `pending_wait` (`identity`, `generation`, `cancellation_eligible`, `expires_ns`). P11-S01/P11-S02/P04-S05 pinned-binary matrix, 100-read passivity, disposable wake, and wait cancellation verified. | `sleepi cancel <id>` cancels an eligible wait once without stopping running siblings; missing/unreadable config stays `unsupported`/`denied`; stale/ineligible waits are refused (exit 5). |
| [NDU Mesh](https://github.com/ndx-au/ndu/tree/1a5dc004) | `ops-man --mesh [--json]` consumes versioned Mesh v1 summaries from local `meshd` (`XDG_RUNTIME_DIR/ndu/meshd.sock` or `NDU_MESHD_SOCKET`), exposing `transport`, `last_valid_age`, `retries`, `rate`, and `degraded_reason` in JSON and compact terminal detail (`mesh-p12` / `scripts/check_p12.py`). | Read-only fleet summary only; no remote control or raw provider data. Live `meshd` and macOS qualification remain pending ([P09-S05](https://github.com/ndx-au/ops-man/issues/60), [P12-S04](https://github.com/ndx-au/ops-man/issues/74)). |

## Replay

Run `ops-man status --fixture demo --json`. Every invocation reports replay mode, a frozen clock and synthetic call records in data.invocations. Neither live executable is needed. `--now-ms 1700000030000` advances collection time by 30 seconds without rewriting observed times. The fixture freshness window is 15 seconds.

Use `partial` to remove Resource Cop, `none` for both missing, or `reorder` to reverse the services. For one failing provider prefix a fault with `rcop-` or `sleepi-`. Available cases are unavailable, denied, unsupported, stale, skew, timeout (100 ms simulated expiry), delay (50 ms), malformed, oversized (over 1 MiB), additive and major (unsupported schema).

## Reproduce the CLI acceptance matrix

Use a Linux checkout with stable Rust, rustfmt, Clippy and Python 3.10+ with venv. Set TMPDIR to a private scratch directory. On a development workstation, use a fresh directory on a mounted build volume for TMPDIR, TMP, TEMP, CARGO_TARGET_DIR, CARGO_HOME and caches. No sibling checkout is needed.

```sh
cargo build --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3 -m venv "$TMPDIR/cli-venv"
"$TMPDIR/cli-venv/bin/python" -m pip install --no-cache-dir 'jsonschema>=4.18,<5'
"$TMPDIR/cli-venv/bin/python" scripts/check_cli.py "${CARGO_TARGET_DIR:-target}/debug/ops-man"
```

The matrix runs the binary with empty HOME and PATH directories outside the checkout. It validates raw stdout, checks stderr and exits separately and rejects six bad controls before reporting success. These checks establish fixture behavior only.

## Linux provider inputs

Put the trusted client executables on PATH. Run `ops-man doctor --json` to see discovered reads, source errors and limitations. Use [the adapter decision](decisions/0001-passive-local-reads.md) for the passivity rationale.

- **Resource Cop history.** The default command is `rcop incidents --history --last 10 --json`. It needs an existing readable user journal. Resources and workloads describe the latest recorded frame and carry `historical: true`. They do not describe current build eligibility. A frame older than 30 seconds or marked stale remains stale. Future timestamps flag clock skew. Memory is in bytes, PSI averages span 10 seconds and swap rates use pages per second. Workload read and write bytes span the reported interval. Group IDs retain provider attribution. Do not sum parent and child rows.
- **Resource Cop status file.** If a trusted collector already publishes v1 status JSON on this host, set `OPS_MAN_RCOP_SNAPSHOT` to that regular file on a local filesystem. Example: `OPS_MAN_RCOP_SNAPSHOT="$HOME/resource-status.json" ops-man resources --json`. This replaces the history input. Invalid files have no fallback. Publish via atomic replacement and restrict access to the operator. Ops Man never creates or updates it. Telemetry age over 15 seconds is stale. Read the governor level, memory, swap, PSI percentages over 10/60/300 seconds, root and temporary filesystem counters and top memory groups where supplied. Snapshot groups are keyed by provider name and cannot establish persistent process identity. CPU utilization, build slots, lease ownership, admission and limits are unavailable. Socket paths and raw status fields outside the allowlist are omitted.
- **Sleepi.** The command is `sleepi status`. Missing default configuration is unsupported. An empty array is a successful empty observation. Unreachable rows remain visible. A mixture of healthy and unreachable services returns partial. A fully unreachable list returns unavailable. Observation age comes from the same host's monotonic clock. Converted Unix times are estimates. Samples older than 30 seconds are stale. The client has no version field. Last activity, group membership and explicit wait eligibility are unavailable.

## Provider checks

Run `python3 scripts/check_providers.py "${CARGO_TARGET_DIR:-target}/debug/ops-man"` with assertions enabled after building. This tests disposable process fixtures v1, including 100 status reads, failure recovery and negative controls. `cargo test --locked --test provider_progress` checks that the first healthy source arrives before a stalled sibling, including the retry window.

For the pinned Linux Resource Cop client, run `python3 scripts/check_rcop_history.py /path/to/ops-man /path/to/rcop`. The harness isolates the environment, writes a synthetic journal, compares raw and adapted output across 100 reads and detects an injected state-file change. No daemon or real leases participate. See [Resource Cop qualification](https://github.com/ndx-au/ops-man/issues/14) and [Sleepi qualification](https://github.com/ndx-au/ops-man/issues/15) for tested revisions and outstanding gates.

## Measured compatibility and remaining gates

| Input | Linux evidence | Limits |
| --- | --- | --- |
| Synthetic fixture-1 and process simulations | [CLI and terminal parity](https://github.com/ndx-au/ops-man/issues/19) at 80×24 and 120×40, both, either or neither | Simulated data alone cannot qualify a provider |
| P08/P09/P12 synthetic convergence & mesh suites | [P08-S06](https://github.com/ndx-au/ops-man/issues/53) passive/legacy fallback suite (`scripts/check_p08.py`), [P09-S04](https://github.com/ndx-au/ops-man/issues/59) mesh isolation suite (`scripts/check_p09.py`), and [P12-S03](https://github.com/ndx-au/ops-man/issues/73) connection health suite (`scripts/check_p12.py` @ `1a5dc004` vectors) | Fixture-verified only; does not qualify live Resource Cop P13, Sleepi P13, NDU `meshd`, or macOS ([P12-S04](https://github.com/ndx-au/ops-man/issues/74)) |
| Resource Cop `4ae8b694c0fcb1e5c323898613f685f1b7076241` + Sleepi `1ea38d47b99859a48dff34ad5a9923eff7c084ba` | Pinned-binary matrix (`scripts/check_p11.py`: both, each alone, neither, version mismatch, permission denied), 100 passive reads with zero lease/journal/service mutations, and disposable Sleepi wake + `pending_wait` cancellation | Results cover these Linux binaries and disposable services |
| Packaged Linux candidate over isolated SSH | [Pinned and fixture evidence](pinned-r7-evidence.md) covers four provider combinations, recovery, passivity and separate ten-minute measurement windows. [Installed SSH gate](https://github.com/ndx-au/ops-man/issues/23) · [Packaged R7 gate](https://github.com/ndx-au/ops-man/issues/39) | Client and target shared one kernel over private loopback. Physical links and multi-host fleet behavior require their own qualification |
| Live mesh and fleet beta gates | [Live meshd gate](https://github.com/ndx-au/ops-man/issues/60) · [Public-beta sign-off](https://github.com/ndx-au/ops-man/issues/65) | Native fleet and public-beta gates remain open |

## Reading events

Run `ops-man events --json` for a single reading. Use `ops-man events --samples 3 --json` to observe changes in one process. The command returns one final report after three completed reads with five seconds between reads. The allowed range is 1–120. Include collection deadlines in automation timeouts. Select an event by exact ID, for example `ops-man events --fixture demo --id s1 --json`.

The timeline combines current provider records with up to 128 recent local changes, newest local change first. Local IDs are scoped to the running session. Local rows have `source: ops-man`, `kind: session` and the time the console observed a change. They describe service or provider state, never a provider's own incident or proof of causation. If no event records are available at startup but a provider responds, the console records provider health observations. After restart that memory is gone. Treat gaps as unknown. The exit code describes the latest collection.

Use `OPS_MAN_HISTORY_LIMIT=100 ops-man events --json` to request more offline Resource Cop history. The requested range is 1–1000 with default 10 for missing or invalid values. The 1 MiB read limit still applies. Lower the limit if a source reports oversized data. Availability depends on the installed client and journal contents.

For parity testing, install `pyte==0.8.2` in the CLI test environment. Run `python3 scripts/check_console.py "$OPS_MAN"` with an absolute binary path and a private scratch directory. Both provider commands are replaced by synthetic processes. The suite compares JSON with decoded PTY frames and challenges identity, unit conversion, unknown measurements, responsiveness and command logs.

For a redacted event capture, replay commands, time and entity filters, and correlation limits, see [incident review](incidents.md).
