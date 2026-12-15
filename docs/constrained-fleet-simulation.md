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

## Isolated packaged process comparison

Export the installed meshd executable and signed disposable manifest through the [P04 package test](fleet-integration.md#optional-package). The installer verifies the signature before the test exports the executable. The trial rechecks its digest against the signed manifest pin. Set the temporary variables and Cargo target directory to private `/mnt/build` scratch before running these commands.

```sh
export NDU_P08_EXPORT="$TMPDIR/p08-package"
cargo test --release --locked --test p04_package export_p08_signed_package -- --ignored --exact
export NDU_P08_MESHD="$NDU_P08_EXPORT/meshd"
export NDU_P08_MANIFEST="$NDU_P08_EXPORT/manifest.json"
export NDU_P08_BASE_NET_NS="$(readlink /proc/self/ns/net)"
for profile in clean constrained disabled; do
  unshare -Urn sh -ec '
    ip link set dev lo up multicast on
    ip route add 224.0.0.0/4 dev lo
    ip link add p08-unused type veth peer name p08-other
    ip link set dev p08-unused addrgenmode none
    ip link set dev p08-other addrgenmode none
    ip link set dev p08-unused up
    ip link set dev p08-other up
    python3 -B protocol/packaged_impairment.py run "$1" \
      --meshd "$NDU_P08_MESHD" --manifest "$NDU_P08_MANIFEST" \
      --runtime "$TMPDIR/process-$1-runtime"
  ' sh "$profile" > "$TMPDIR/process-$profile.json"
done
python3 -B protocol/packaged_impairment.py check "$TMPDIR/process-clean.json"
python3 -B protocol/packaged_impairment.py check "$TMPDIR/process-constrained.json" --controls
python3 -B protocol/packaged_impairment.py check "$TMPDIR/process-disabled.json"
```

The runner checks the namespace before opening sockets. Each profile observes 225 seconds with matched 5-second fixture cadence. A private fixture publisher atomically refreshes provider snapshots once per second during the enabled runs. Two persistent TCP readers reach the installed daemon through separate userspace relay paths. Each successful frame passes through the Ops Mon or Ops Man fixture-viewer subprocess. The constrained relay applies the profile's serialization cap and 300 ms propagation per direction to its UDP payload chunks. It discards the selected first arrival in each 50-packet block and carries the replacement after one profile RTT. Its impaired TCP path closes at 60 seconds and defers connection attempts for the remaining outage, using the P07 retry schedule. The actual TCP connection reopens after restoration.

The report separates startup interface counters, steady bidirectional interface counters, UDP relay transfer/retry bytes and observed mDNS payload bytes. It records CPU time and sampled RSS for the daemon process, elapsed wall time, delivered samples, missing cadence slots, percentiles of the oldest provider age per frame after measured relay and fixture-viewer processing and actual reconnect timings. This profile does not enable transport keepalives. Suppressed TCP dials send no wire bytes. The successful TCP dial contributes to the aggregate interface counters, without per-stage TCP header attribution. The relay bounds payload dispatch and observes reconstructed messages, while Linux retains normal TCP behavior on loopback. Keep these results distinct from a kernel packet-loss experiment, a native viewer run and physical network qualification.

The disabled profile invokes only the installed status entry point and checks that it left no worker, endpoint or traffic. Enabled profiles confirm unselected-interface silence, explicit daemon exit and endpoint removal, and preservation of provider fixture contents and a separate inert process. Challenge controls seed stale frame sequence, a stale Resource Cop age while other providers stay fresh, missing Sleepi age evidence, a packet on the unselected interface, missing recovery, a surviving owned worker and a terminated unrelated worker into copies of a real constrained report.
