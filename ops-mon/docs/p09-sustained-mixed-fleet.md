# P09 sustained mixed-fleet replay

An optimized Ops Mon build at `df64273201b46deb2c2881fcd20567db187f51c0` measured **1.040% of one core** over 604.90 seconds of mixed-fleet interaction. The gate requires under 1%. The previous 1.02% diagnostic and this longer sample both missed the limit. The physical Mac trial is tracked separately in #42.

## Workload and results

Run on Debian 13 x86-64, Linux 6.12.121, Rust 1.97.1, Python 3.13.5 and pyte 0.8.2. The release binary SHA-256 was `94b8e8757fd52eb2e33a5366c5f7a8310242764c1b009113a83635946edd89a3`. The workload used one real local Linux collector, two simulated macOS remotes and one simulated Linux remote, a one-second interval, two collector slots, and two failed calls followed by recovery on the lossy peer. The scripted PTY exercised grid and slideshow, pause and resume, resize through 120×40, 40×12, 32×16, 20×6 and 80×24, and repeated navigation.

| Measurement | Observed |
| --- | --- |
| Dashboard CPU | 6.29 seconds across 604.899 seconds, 1.040% of one core |
| Waited collector CPU | 115.06 seconds, equivalent to 19.0% of one core over the window |
| p95 key-to-visible-frame latency | 7.55 ms across 1,471 key inputs |
| Peak dashboard RSS | 3,912 KiB |
| Maximum active collector children | 2 |
| Terminal bytes read by the harness | 228,866 across the window, approximately 378 B/s |
| Lossy peer collection attempts | 604 |

The healthy aliases met the no-catch-up-calls assertion. The lossy peer returned to a healthy status in the selected slideshow panel. The test verified restoration of terminal settings and reap of every logged collector PID after quit. Transmission here is simulated. The recorded bytes are PTY traffic.

## Reproduction

Use the accompanying harness revision and the release binary compiled from the pin.

```bash
cargo build --locked --release -j1
python3 tests/mixed_fleet_loss.py --binary "$CARGO_TARGET_DIR/release/ops-mon" --seconds 600
```

The original harness stopped on a genuine local Linux `io stall10s 0.00%` before the measured section. The updated check scopes fabricated zeros to fixture data. It verifies recovery on the lossy peer's actual panel, uses a full 600-second navigation window and computes CPU against elapsed monotonic time. The standalone fabricated-zero and 142.50 ms latency controls failed with their expected assertions. The R5 comparator separately rejected all nine single-limit mutations, including exactly 1% dashboard CPU.

## Next investigation

An in-flight Linux /proc snapshot at 529 seconds showed 376 UI-thread ticks and 170 ticks across the two dashboard collector threads. This places about 69% of the dashboard CPU on the UI thread. Waited child CPU is separate. Hardware performance counters were unavailable with the host's existing settings.

The UI loop currently clones the display profile and merges observations on every event poll, including iterations with no redraw. Test caching the display profile until the mesh snapshot changes and preparing observations only when the frame is dirty. Compare using the same sustained fixture, and rerun terminal lifecycle and live mesh checks before claiming recovery.

## Fix pass 1 replay

The event loop now rebuilds the display profile when the mesh snapshot changes.
It merges observations only for a redraw with mesh enabled. With mesh off, the
frame reads the pool's existing observations directly. The same poll interval,
SSH fixture, input cadence and assertions apply.

| Measurement | Optimized candidate |
| --- | --- |
| Dashboard CPU | 0.876% of one core over 604.839 seconds |
| Waited collector CPU | 115.96 CPU-seconds, measured separately |
| p95 key-to-visible-frame latency | 6.89 ms across 1,471 inputs |
| Peak dashboard RSS | 4,256 KiB |
| Maximum active collector children | 2, all reaped |
| Terminal bytes | 221,415 |
| Lossy peer attempts | 604 |

The run used Debian 13 x86-64, Linux 6.12.121, Rust 1.97.1, Python 3.12.13
and pyte 0.8.2. The baseline harness used Python 3.13.5. The Rust process CPU
counter excludes collector subprocesses. This was one candidate acceptance run
on the Linux development host.

The release binary was built from signed `67a5b68e10604ac1ddf41ac12fe99c8385867645`
with SHA-256 `9bd4796580deee960d3e78c155cd9f63c4857feece2f2b4e23e8c0a9b1028ad0`.
Both deliberate controls failed as expected. The fabricated zero was rejected,
and 142.50 ms response latency exceeded the 100 ms budget. Terminal restoration,
resize, pause, recovery and the no-catch-up assertions passed. Physical macOS
qualification remains open on #42.
