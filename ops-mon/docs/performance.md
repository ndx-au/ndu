# Measuring a continuous session

[The release workload](../tests/performance.py) drives the actual executable through an 80×24 Linux pseudo-terminal. It requires Python 3 and pyte (tested with 3.13.5 and 0.8.2). Neither is needed to run Ops Mon.

From the checkout with a writable temporary directory and pyte installed, run

```sh
cargo build --release --locked
python3 tests/performance.py "${CARGO_TARGET_DIR:-target}/release/ops-mon"
```

Allow a little over ten minutes. The script prints JSON and exits unsuccessfully if a budget or behavioral check fails. Add `--smoke` for a 12-second diagnostic with ten inputs. Only the default 600-second run with 100 inputs qualifies.

## What the numbers cover

- Eight synthetic SSH aliases, five-second refresh, four workers, three-second timeout, default metrics, ASCII grid, monochrome. The dashboard can only find a recording fake SSH program in its test PATH. Seven instances delay 100 ms and return Linux counters. One sleeps for 60 seconds on every invocation, forcing the dashboard to enforce its timeout. Each alias must be called throughout, with no gap over the six-second check boundary.
- The first frame must contain the initial grid position, waiting status and quit hint before any collector can reply. Timing starts before PTY creation and ends when pyte decodes that frame. During warmup, help stays visible for 3.2 measured seconds across arrivals, age changes and timeout. Any output during this unchanged interval fails.
- After four seconds of warmup, the driver sends `l` every six seconds and requires both the expected position and the selected alias in the reconstructed terminal. The 95th sorted latency of 100 includes PTY delivery and local decoding. Network transit and physical screen refresh are outside this test. Terminal traffic counts raw output bytes during steady use.
- Every 200 ms the driver samples the dashboard under `/proc`. CPU uses the change in process user and system ticks divided by the kernel clock rate and elapsed wall time. Child CPU uses separate waited-child ticks. Traffic covers the fixed query argument and simulated reply payload for calls started in the interval. Encryption, handshakes, remote execution and network overhead depend on the real SSH environment.
- Peak memory uses the maximum of sampled RSS and the kernel RSS high-water mark. The harness compares median RSS over the first and last 50 observations, checks idle descriptor counts in both windows and bounds sampled children across all threads. It permits eight transient descriptors per concurrent spawn for standard streams and pipes. On quit it verifies the exit code, terminal restoration and disappearance of every recorded collector PID. These checks bound the observed run and cannot rule out slower leaks.

## Release result (M3 · P07)

Tested on Linux 6.12.121 x86-64 (release build `--locked`). The 600-second steady trial ran 2026-12-15 UTC.

| Measure | Observed | Requirement or check |
| --- | --- | --- |
| Dashboard CPU | 0.600% of one core | Under 1% |
| Peak dashboard RSS | 3,364 KiB | Under 32 MiB |
| First frame | 14.28 ms | Under one second |
| Key response | 9.80 ms p95, 14.43 ms maximum | p95 under 100 ms over 100 inputs |
| Terminal output | 100,127 bytes (166.9 B/s) | 0 bytes during static help |
| Dashboard RSS change | +12 KiB across the two windows | Flag growth of 1 MiB or more |
| Open descriptors | 6–14 sampled | Idle count 6 initially and 6 at the end |
| Fake SSH processes | 960 steady, 120 per alias | Up to four active, zero remaining after quit |
| Collector CPU | 37.11 CPU seconds (6.19% of one core) | Separate from dashboard CPU |
| Collector payload | 241,920 bytes sent, 161,280 bytes returned | Simulated application payload only |

The measured interval lasted 600.002 s and included 3,002 resource samples. Exit and cleanup took 69.19 ms. The launch count including warmup was 968.

### Opt-in mesh overhead (12 s fixture comparison)

Measured separately with `--mesh` and `fixtures/mesh/peers-multi.json` (three mesh peers appended to the eight synthetic hosts) against a 12-second standalone baseline on the same release binary:

| Measure | Standalone (12 s) | With `--mesh` (12 s) | Mesh delta |
| --- | --- | --- | --- |
| Dashboard CPU | 0.666% | 0.740% | +0.074% |
| Peak dashboard RSS | 3,364 KiB | 3,424 KiB | +60 KiB |
| First frame | 16.64 ms | 21.91 ms | +5.27 ms |
| Open descriptors | 6–10 | 6–10 | 0 |
| User-scoped lease | None | Released on exit | Verified |

## Negative controls

In separate disposable source copies, rebuild with `cargo build --release --locked` after each single change to [the event loop](../src/app.rs), then rerun the same script with `--smoke`.

1. Sleep for 150 ms immediately inside the key event arm. The p95 check must reject the additional latency.
2. After obtaining `now` on every loop iteration, force `terminal.clear()?`, reset `previous` to `Buffer::default()` and set `dirty` to true. The static help screen must detect the redraw.

Both controls failed as expected. The injected delay produced a 160.31 ms p95. Continuous redraw emitted 39,168 bytes on static help. A separate check passed compliant data into `check()`, then changed each of nine fields in isolation. It rejected 1,000 ms startup, one unchanged byte, 100 ms p95, 1% CPU, 32 MiB peak RSS, 1 MiB growth, five children, 33 extra descriptors and a one-descriptor rise at idle.

[Qualification evidence](https://github.com/ndx-au/ops-mon/issues/16) includes the tested revision and control results. See [client qualifications](clients.md) for Herdr results and the outstanding Moshi trial.
