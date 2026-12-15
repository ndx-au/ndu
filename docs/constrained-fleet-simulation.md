# Constrained fleet simulation

Use the deterministic harness to compare virtual Mesh v1 sessions with the same seed and two synthetic paths. The P07 cadence vector supplies the frame envelope. The unchanged canonical Mesh summary supplies a full provider snapshot. The harness uses the P07 latest-only queue and backoff implementation, the Mesh summary decoder, and the two P04 fixture-viewer paths. The fixture viewers process the final observed frame per path.

Run from the repository root, with the temporary variables set to a private job directory on `/mnt/build`.

```sh
python3 -B protocol/impairment.py run clean --seed 42 > "$TMPDIR/p08-clean.json"
python3 -B protocol/impairment.py run constrained --seed 42 > "$TMPDIR/p08-constrained.json"
python3 -B protocol/impairment.py run constrained --seed 42 > "$TMPDIR/p08-constrained-repeat.json"
cmp "$TMPDIR/p08-constrained.json" "$TMPDIR/p08-constrained-repeat.json"
python3 -B protocol/impairment.py check "$TMPDIR/p08-constrained.json"
python3 -B protocol/impairment.py run disabled --seed 42 > "$TMPDIR/p08-disabled.json"
python3 -B protocol/test_impairment.py
```

The virtual scheduler uses integer milliseconds and FIFO order per path and direction. The [versioned profiles](../protocol/fixtures/p08-profiles.json) use decimal kbit/s. Each serialized application message is split into up to 128 payload bytes per model packet. Each packet's transmission time rounds up to a millisecond. Constrained propagation is 300 ms per direction after serialization. Each direction on each path has a seeded loss schedule with one selected position per block of 50 packets. Partial blocks may differ from 2%. The imposed outage takes precedence when a packet's transmission or propagation intersects the outage window. The report counts scheduled random losses and outage drops individually.

The workload runs for 600 seconds after the initial handshakes start, with samples at 5 through 595 seconds, keepalives while connected, and discovery probes every 30 seconds after the first half-minute. The impaired path disconnects at 60 seconds and is available again at 150 seconds in the constrained profile. The healthy path retains the same rate, RTT and packet loss with no outage. Failed reconnects schedule the P07 jittered delays from observed attempt completion. Recovery time runs from path restoration until delivery of the first current full snapshot. Freshness uses the Ops Mon source age plus elapsed virtual time since generation, observed at the sampling ticks. Age percentiles describe arrival samples only. Missed samples use 119 expected cadence slots per path.

Counters record **attempted modeled application bytes** in each direction, including packets lost after enqueue. The report separates the initial handshake bytes from telemetry, discovery, keepalive and reconnect attempts. It includes only packets whose modeled serialization starts before the 600-second boundary. The profile models payload packetization without TCP retransmissions, congestion control, headers or OS scheduling. Process CPU and RSS are unknown and encoded as null. Preserve these simulation reports as a separate evidence row from disposable packaged daemon, SSH, physical LAN, and tailnet runs.

The trace checker validates packet timing, the seeded loss schedule, connection transitions, decoded-frame identity and freshness, retries, reported bytes, and disabled behavior. The tests challenge the same gate with wrong profile values, missing or delayed outage, wrong packet timing and loss, duplicate delivery, stopped healthy path, delayed recovery, hidden traffic, and disabled activity or workers.
