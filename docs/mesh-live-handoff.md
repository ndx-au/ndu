# Live mesh handoff on Linux

This is an isolated Linux x86-64 qualification with pinned, debug-built binaries and private Unix sockets. Resource Cop sampled every five seconds with the governor disabled. The two Ops Man terminals negotiated regular observer subscriptions while the real exporter sent provider samples to the separate ingress socket.

| Component | Source revision | Executable SHA-256 |
|---|---|---|
| meshd | `fc3e21c3284a575a156e49c155e1ce35a905396f` | `9b88b1c610435655f9364165a324cb50edd0c889c93536c15f7dbd07005c4227` |
| resource-copd | `0358205` | `292cb29709dde4072eb5bb66730822ddb6e99fe16cd62f39b1c617849c8281a5` |
| rcop | `0358205` | `448b4cb78551b0e1a23b85625eb69acae59b59268119c7cc653f2872bcd99744` |
| ops-man | `3cd0c4be279470dc2eae231a1ed9b4d654de4302` | `e89218874c5029b6bc95cdde35b97610f6042ccc3e97ca46567b97ae61ce5cef` |
| old-ops-man | `44b60e1` | `35ce3c36f442212cadb43c9f9135881f4cb04dea83e45161a5d5072e1fd0c7f7` |

## Viewer and provider results

- The actual terminal readings agreed on the originating sampler session. Viewer sequence and reported age pairs were `[[2, 567], [2, 567], [3, 565]]`. The survivor advanced after its peer quit. A later observer read returned sequence 4 after the idle sampler stopped advancing.
- The daemon held 8 descriptors at idle and 10 while both dashboards were attached. Descriptors returned to idle after quitting. The paused-terminal and ordinary exits took [15.72, 60.13] ms.
- An existing viewer recovered from the daemon restart in 10426.02 ms. Nineteen passive snapshots succeeded throughout an additional 95-second daemon outage. The exporter caught the disconnect and reconnected. Both viewers stayed up.
- An unmodified Resource Cop daemon, the new ingress and two independent protocol readers verified equal frames, age, provider expiry and a new exporter session on restart. Their sequence, provider age in milliseconds and combined NDJSON bytes were `[[0, 936, 362], [1, 935, 362], [2, 950, 362], [3, 949, 362]]`. A separate observer read measured [180, 180, 180] NDJSON bytes per frame for one subscriber. These bytes exclude the subscribe handshake, acknowledgment and any network framing.
- The governor remained at L0 Healthy during all sampled live windows. No active leases appeared in status or snapshots. The harness ran only read-only viewers and its own disposable services. It cleaned up its sockets and child processes.

## Sampled costs

Each window sampled status, snapshot and meshd process counters once per second. The two Resource Cop CPU columns are deltas from distinct threads, as reported by Resource Cop. Daemon RSS is process RSS. Exporter storage is the reported allocation estimate and is already within that process. Mesh CPU comes from Linux process ticks at 100 ticks per second, so a 15-second window can miss sub-tick work. Descriptor counts include the immediate sampled process. The extra cost of the repeated status probes is included. These measurements characterize local debug-built IPC. The separate fleet wire budget requires its own transport trial.

| Window | Seconds | Daemon CPU µs | Exporter CPU µs | meshd CPU ticks | Daemon RSS B (final) | Exporter estimated B (final) | meshd peak RSS B sampled | Exporter max sampled queue depth |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| disabled | 15.0 | 41883 | 0 | 8 | 7819264 | 0 | 3416064 | 0 |
| enabled idle | 15.0 | 44168 | 739 | 9 | 7864320 | 680 | 3416064 | 0 |
| dual viewers | 15.0 | 43036 | 899 | 9 | 7884800 | 681 | 3416064 | 0 |
| recovery | 15.0 | 101670 | 842 | 10 | 7917568 | 675 | 3420160 | 0 |
| producer restart | 15.0 | 47087 | 788 | 8 | 7856128 | 680 | 3420160 | 0 |

## Reproduction and controls

Check out signed Ops Man `56e9b9e` for the terminal harness and install `pyte==0.8.2` in an isolated Python environment. Stage the digest-matched binaries above, including the old Ops Man control. Use a private short temporary directory for Unix socket paths.

```sh
python -B scripts/check_rcop_handoff.py OPS_MAN_CHECKOUT \
  OPS_MAN MESHD RESOURCE_COPD RCOP OLD_OPS_MAN
python -B scripts/test_rcop_ingress.py MESHD RESOURCE_COPD RCOP
python -B scripts/test_rcop_ingress.py MESHD RESOURCE_COPD RCOP --old-socket
```

The last command failed with `live Resource Cop readings missing`. Disabling the exporter produced no fresh provider. The pre-handshake Ops Man binary failed its live display check and a deliberately retained subscriber failed the cleanup assertion.

The ingress suite exercised replay freshness, oversized frames, private-field forwarding and provider restart. Its negative mutations and native Linux/macOS results are recorded under [NDU #81](https://github.com/ndx-au/ndu/issues/81). The provider bounds checker rejects a duplicate sampler, an unbounded queue, a leaked worker and blocked passive reads through the [Resource Cop P17 verified controls](https://github.com/ndx-au/resource-cop/issues/94).
The four Resource Cop P17 controls also passed in a clean rerun at the pinned revision using `cargo test --locked -j1 -p rcop --test p17_provider_cost p17_s03_known_bad`. The existing neighboring Resource Cop process stayed alive throughout.

## Field handoff

Repeat on an approved host with supported signed packages, an owner-private runtime directory, separate producer and observer sockets and no changes to existing protections. Start in passive observation mode. Record controls and costs before, during and after a real opted-in workload. Keep Linux/macOS and LAN or tailnet qualification under their owning issues.

[NDU #82](https://github.com/ndx-au/ndu/issues/82) · [Resource Cop #95](https://github.com/ndx-au/resource-cop/issues/95) · [Ops Man #60](https://github.com/ndx-au/ops-man/issues/60) · [Ops Man #74](https://github.com/ndx-au/ops-man/issues/74)
