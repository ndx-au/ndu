# Packaged Ops Man with isolated pinned providers

The signed harness revision was `d7473e9`. The installer archive came from the GitHub-hosted [candidate build at f20a5e8](https://github.com/ndx-au/ops-man/actions/runs/49666854177). The harness branch and the reviewed terminal-fix revision use the same executable sources.

| Input | Provenance |
|---|---|
| Package | SHA-256 `d9247cdc31724ec8fd821cd623ac61630685a554fb0a00ce4fbedcddcea57281` |
| Installed executable | SHA-256 `421e02b0b7ea05d17706cfda1c22116758d8763b3f8ddb66c3497c3cfadcac83` |
| Resource Cop client and daemon | `4ae8b694c0fcb1e5c323898613f685f1b7076241`, locked debug build |
| Sleepi | `1ea38d47b99859a48dff34ad5a9923eff7c084ba`, installed in a disposable Python 3.12.13 environment |
| Terminal and transport | 120×40 PTY, Crossterm 0.28.1 with the tracked patch, pyte 0.8.2, OpenSSH 10.0p2 to AsyncSSH 2.24.2 |

Tests ran on a Debian 13 x86_64 Linux host. The OpenSSH session traveled over private loopback in a Linux user and network namespace. Client and target shared the same host kernel. The application fixtures had no connectivity to external services. The pinned snapshot path used a separate Resource Cop instance with its governor disabled, a fresh state directory and two disposable Sleepi services. No leases were present. Provider metrics apply to those specific processes and populations.

The package check passed checksum validation, fresh installation, atomic replacement and removal. It rejected a corrupt archive and mutations to the shell profile, service starts, configuration and lease sentinels. The package also passed the console and incident suites, including controls for a blocked renderer, wake on refresh, secret leakage and unsafe terminal data.

For local live passivity, `scripts/check_p11.py` completed the four provider combinations and 100 passive reads in 46.95 seconds with unchanged state. The permission-denied controls ran after dropping DAC override and DAC read/search from the test namespace. This avoided a false result from testing mode-000 files with namespace capabilities. The separate wake and cancel controls used only disposable services.

The commands and setup for the timed windows are in [the distribution guide](distribution.md).

## Synthetic R7 workload

The installed package passed the 600.04-second fixture run with 100 services, 100 workloads, 1,000 events and 100 navigation inputs. On an eight-logical-CPU Intel Xeon E5-2690 v4 host with Linux 6.12.121, console CPU was 1.22% of one core, p95 latency was 16.04 ms, and peak console RSS was 25,680 KiB. Combined CPU was 4.70%. Six idle FDs and zero idle children were stable across all full seconds. Peak descriptors and direct children were 14 and two. Both fake provider commands ran 117 times. The first healthy frames with each stalled peer arrived in 149 and 191 ms. The delayed-render control produced 162.60 ms p95 and was rejected. The fixture and the pinned-provider window overlapped on the same host.

## Pinned providers through an isolated SSH session

All four provider combinations matched between the installed CLI and TUI. Each stalled source exposed a healthy sibling within one second (872 and 223 ms). Both providers recovered before the timed run. The default five-second refresh delay remained configured. With provider execution included, each client completed 105 polls in 600.05 seconds, or roughly one completion per 5.7 seconds.

| Metric | Observed |
|---|---:|
| Timed window | 600.05 s |
| Console CPU | 0.252% of one core |
| Console peak RSS | 4,780 KiB |
| Key p95 over 100 inputs | 14.70 ms |
| Combined console and waited descendant CPU | 14.445% |
| Sum of console and client peak RSS | 52,352 KiB |
| Sum of console and client sampled FD maxima | 28 |
| Console idle FDs and children | 6 and 0 |
| Console sampled peak FDs and direct children | 14 and 2 |
| rcop client calls, CPU, peak RSS | 105, 0.178%, 8,588 KiB |
| rcop sampled peak FDs and direct children | 5 and 0 over 105 calls |
| sleepi client calls, CPU, peak RSS | 105, 11.160%, 38,984 KiB |
| sleepi sampled peak FDs and direct children | 9 and 0 over 105 calls |

Summed maxima are from separate process samples. They include the console and measured clients. They exclude the command wrappers and background daemons and do not represent simultaneous use.

- `sleepi` used 0.000 CPU seconds over 10.03 quiet seconds and 0.260 CPU seconds over 613.30 seconds of matrix, measurement and controls. Peak RSS through the active interval was 39,528 KiB, with FD endpoints 16 and 14 and 0 direct children at the end.
- `resource-copd` used 0.000 CPU seconds over 10.03 quiet seconds and 1.360 CPU seconds over 613.30 seconds of matrix, measurement and controls. Peak RSS through the active interval was 7,376 KiB, with FD endpoints 10 and 10 and 0 direct children at the end.

Service starts, application traffic, configuration, offline history and lease counters stayed unchanged. The injected wake and lease mutations failed their respective checks. Pausing the server-side renderer raised the SSH key p95 to 159.66 ms and failed the same timing check. This scope covers disposable pinned providers and loopback SSH on one host. Fleet, physical-network and release qualification remain separate.

## Independent replay

Reviewed 2026-12-15 at signed `d64edf0`. Exact candidate archive SHA-256 `d9247cdc31724ec8fd821cd623ac61630685a554fb0a00ce4fbedcddcea57281` and installed executable SHA-256 `421e02b0b7ea05d17706cfda1c22116758d8763b3f8ddb66c3497c3cfadcac83` from hosted revision `f20a5e8`. The executable source tree agrees with reviewed signed revision `d64edf0`.

| Workload | Window | Console CPU | Peak RSS | Key latency p95 | Blocked renderer p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full R7 fixture over 120×40 PTY | 600.046 s | 1.195% | 25,600 KiB | 17.63 ms | 162.96 ms |
| Real pinned providers over private SSH | 600.020 s | 0.253% | 4,688 KiB | 17.83 ms | 159.65 ms |

Fixture console and waited child CPU were 4.596% combined. The pinned SSH console and waited child CPU were 14.126% combined. Idle samples in both runs held at six descriptors and zero children. See the implementation evidence for client and daemon measurements.

An isolated Debian 13 x86_64 checkout passed Rust 1.97.1 format, strict project Clippy, locked build and 25 Rust tests. Python 3.12.13, pyte 0.8.2 and AsyncSSH 2.24.2 drove the tests. `scripts/check_package.py` verified the checksum, fresh install, atomic replacement and removal in a private namespace with linked libraries. It rejected an altered archive and changes to preferences, starts, configuration and leases. The installed binary passed `check_cli.py`, `check_providers.py`, `check_console.py`, `check_actions.py`, `check_incidents.py` and `check_remote.py`.

The full fixture was `scripts/benchmark.py <installed binary>`. The SSH test ran `scripts/check_pinned_ssh.py <installed binary> <rcop> --seconds 600 --resource-copd <resource-copd>` over private loopback with OpenSSH. Both pins were rebuilt or installed independently from source. Resource Cop was `4ae8b694c` with its governor disabled and Sleepi was `1ea38d47`. The SSH client and target shared a Linux kernel. The real-pin benchmark used two disposable services and the live 256-slot journal contract. The 100-service, 100-workload and 1,000-event benchmark used provider fixtures.

All four live provider combinations agreed between the installed CLI and TUI. With each provider stalled in turn, the first healthy sibling arrived in 952 and 276 ms. Healthy operation resumed in the timed window. The redaction, injected wake, lease mutation, and delayed-render controls failed as expected. The fixture check also rejected shortened duration and incomplete cardinality. A separate real lease acquisition and expiry experiment observed 0 → 1 → 0 during idle and across eight intermediate Ops Man resource reads. No start, wake, provider configuration, or lease mutation occurred during the passive measurement.

`scripts/check_p11.py` ran with DAC override and read/search capabilities dropped and Resource Cop containment disabled. One hundred passive reads left service, journal, configuration and lease state unchanged. The real Sleepi provider accepted one cancellation of an eligible wait while its running sibling stayed ready. Stale and unsupported cancellation were refused. CLI and PTY action tests rejected stale generation, duplicate writes, dispatch to the wrong ID, a sibling stop and an extra lease command.

The candidate passes the isolated Linux scope. Live fleet, physical-device and public-beta acceptance retain their separate gates.
