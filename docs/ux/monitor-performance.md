# Ops Mon M7 performance and Herdr retest

The December 2026 trial used the published Linux x86-64 release build of candidate `9f85664`, artifact `ops-mon-linux-x86_64`, on Debian Linux 6.12.121 x86-64 with eight logical CPUs. The executable reported `ops-mon 0.1.0`. Python 3.13.5 and pyte 0.8.2 decoded the test terminals. The sessions used private configuration and runtime directories. The fleet benchmark used simulated SSH, and the local and Herdr trials ran with mesh disabled. [Candidate artifact run](https://github.com/ndx-au/ndu/actions/runs/49813953657)

## Eight-host fleet workload

Run `python3 -B ops-mon/tests/performance.py PATH_TO_OPS_MON` with the downloaded binary. The release workload drives an 80×24 PTY for 600 measured seconds with eight hosts, 100 navigation inputs, five-second polling, and a stalled collector. The candidate changed the help panel’s wording. The benchmark now waits for its heading and quit hint before checking that the panel emits no output while unchanged. [Release workload and budgets](../../ops-mon/docs/performance.md)

The 600.003-second run passed with 3,002 resource samples. The test verified terminal restoration and reaped all recorded collectors.

| Measure | Observed | Budget or behavioral check |
| --- | ---: | --- |
| Dashboard CPU, one core | 0.742% | Below 1% |
| Peak dashboard RSS | 3,816 KiB | Below 32 MiB |
| First frame | 17.04 ms | Below 1 s and before collector results |
| Response to 100 keys | 8.02 ms p95, 15.62 ms maximum | p95 below 100 ms |
| Static help output | 0 B | Zero output during the unchanged window |
| Steady terminal output | 94,304 B, 157.2 B/s | Measured |
| Median dashboard RSS drift | +24 KiB | Below 1 MiB |
| Open descriptors | 6–15 sampled, 6 at idle in both windows | Bounded with no idle growth |
| Collectors | 960 steady calls, 120 per alias, 0–4 concurrent | Poll intervals below 6 s, no collector remaining on exit |
| Collector CPU | 60.84 CPU seconds | Measured separately from dashboard CPU |
| Simulated collector payload | 241,920 B queried, 165,480 B returned | Application payload |
| Quit and cleanup | 38.56 ms | Successful exit and restored PTY |

Two independent copies of the 12-second smoke test exercised the measurement controls. Adding 150 ms between the input timestamp and sending `l` produced 158.49 ms p95 and failed the latency budget. Writing a four-byte ANSI reset into the PTY during static help failed the output budget with four observed bytes.

## Local diagnostic overhead

Use an 80×24 PTY and the same local-only ASCII profile for both commands. Set `version` to 1, `refreshSeconds` to 5, `staleSeconds` to 20 and `mesh` to `false`, and use a single local host with ID `fixture`. Run `ops-mon --config PROFILE` for aggregate collection in the grid and `ops-mon --config PROFILE --standalone` for local diagnostic collection. Open help with `?`, wait six seconds, then sample the process every 200 ms for 60 seconds. Repeat in grid, diagnostic, diagnostic, grid order. Drain terminal output throughout, then close help, confirm the original view, and quit with `q`. Compare the saved and restored PTY settings.

CPU uses the elapsed `utime` and `stime` ticks of the dashboard, expressed as a share of one core. Peak RSS uses `VmHWM` and sampled `VmRSS`. The `syscr` delta in `/proc/PID/io` counts read calls by the dashboard. The diagnostic help header retains sample age, so the comparison includes its measured output and event-loop work. The host showed 439–443 numeric `/proc` entries at the end of the trials. The fleet benchmark was collecting on the same machine during these local trials.

| Measure | Aggregate grid | Standalone diagnostics |
| --- | ---: | ---: |
| Dashboard CPU, one core | 0.200–0.233% | 1.100–1.133% |
| Peak dashboard RSS | 3,616–3,652 KiB | 4,136–4,248 KiB |
| First frame | 12.33–16.78 ms | 16.88–17.87 ms |
| Dashboard read calls per minute | 840 | 67,834–68,511 |
| Child CPU per minute | 0.03–0.04 s | 0.04 s |
| Open descriptors | 6–7 | 6–8 |
| Output with help open | 0 B | 1,098–1,116 B |

Diagnostics added about 0.90 percentage points of a core and 484–632 KiB peak RSS in the adjacent pairs. The R5 CPU budget applies to the eight-host workload. [R5 acceptance budgets](../../ops-mon/PRD.md#r5--acceptance-budgets)

## Herdr split smoke

Herdr 0.8.2 ran in a fresh named session with background update checks disabled. An xterm-compatible 106×13 outer PTY gave two side-by-side 40×12 panes. `ops-mon --standalone` opened Overview in the left pane. `2` selected Processes. Typing `6` while the right pane had focus left Processes visible in the dashboard. Returning focus and pressing `6` selected Trends. Expanding the outer PTY to 146×19 increased the left pane to 60×18. Trends remained selected at both sizes and after returning to 40×12. Pressing `q` exited to the shell and restored the pane’s `stty -g` settings. Detaching the Herdr client restored the outer PTY settings.

With focus deliberately left in the right pane, the Trends assertion timed out after two seconds. The direct `python3 -B ops-mon/tests/terminal_lifecycle.py PATH_TO_OPS_MON` run also passed, reaping the fixture collector in 21–74 ms across seven shutdown cases and rejecting detached input.

The physical [Moshi trial](https://github.com/ndx-au/ops-mon/issues/19) remains open. This acceptance used the Linux artifact and Herdr with a local PTY.
