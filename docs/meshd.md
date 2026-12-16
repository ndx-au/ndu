# Mesh daemon

**Alpha.6 limitation.** The installer’s optional service starts a local broker. It does not publish live Ops Mon metrics or discover other machines. A running daemon can return empty observations. For a working fleet view today, use [configured SSH hosts](../ops-mon/docs/configuration.md). See the [first-use trial](ux/mesh-trial.md) for the tested behavior.

## M7 candidate

Open `ops-mon` to see local diagnostics. When another participating machine sends a fresh observation, the dashboard switches to the fleet grid. A discovered peer can be waiting for its first reading. Compare `ndu mesh status` and `ndu mesh peers` to distinguish an inactive broker, a missing route and missing measurements.

Normal installations use a managed user service when available. Interactive viewers read a permitted running broker and never start one. Automatic mode uses the Tailscale CLI and the selected tailnet interface, subject to network policy. If Tailscale is unavailable, local monitoring continues. LAN publication requires consent for the identified LAN. Unknown networks remain off. The automatic TCP port is 43111.

**Who can read the data?** Mesh has no application login. Treat every reachable peer on a participating network as a potential reader. The stream carries aggregate measurements such as CPU, available memory, pressure and service counts. Process names, PIDs, command lines and service names stay local. Peer identifiers are labels and do not establish identity.

| Goal | Command |
| --- | --- |
| Inspect automatic participation | `ndu mesh status --json` |
| See peer observations | `ndu mesh peers` |
| Skip participation for this viewer | `ops-mon --standalone` or `ops-man tui --standalone` |
| Stop automatic participation persistently | `ndu mesh disable` |
| Restore automatic participation | `ndu mesh enable` |
| Allow or refuse the current LAN | `ndu mesh lan allow` or `ndu mesh lan deny` |
| Clear the current LAN decision | `ndu mesh lan forget` |

A standalone viewer leaves other users of an existing broker alone. Use the persistent disable command to withdraw the managed installation. Explicitly operated legacy brokers retain their original lifecycle.

## Manual broker operation

Running `meshd`, `meshd status` or `meshd peers` never starts a daemon or opens a listening socket. `--json` on status or peers provides a stable machine-readable result. The owner-only status path reports the selected interface, running or degraded state, the opted-in listening address and peer route states. A peer entry can show a conflict or a rejected telemetry probe.

- `meshd run` starts a local endpoint in the foreground. It requires an owned, private `XDG_RUNTIME_DIR`. The regular subscription socket never accepts a control request. The separate owner-only management socket supports status, peers and stop.
- `meshd enable` installs and enables the persistent Linux systemd user service. A missing or rejecting user service manager reports failure. Retry enable after resolving the manager, or disable to withdraw participation. A running service does not stop as its last viewer disconnects.
- `meshd disable` removes the managed opt-in and stops meshd. `meshd stop` stops the active daemon only. Neither command operates sibling providers or modifies their data.
- `meshd run --listen lo=127.0.0.1:43111` exposes read-only TCP on the specified IPv4 interface address. The address must belong to a currently active interface. The command accepts no wildcard. Repeat `--listen` to select up to eight different interfaces. With only `--listen`, discovery stays off.
- Add `--lan` for mDNS on the selected interfaces. Add `--tailnet-directory IP:PORT` for the independently opted-in directory when only one interface is selected. Use `--tailnet-directory IFACE=IP:PORT` to select a source interface when using more than one. The interface and port are set explicitly. Run release qualification on approved links before offering wider access.

## Network behavior

A TCP client can keep one connection open. It sends `next\n` for the latest validated NDJSON summary. One outstanding demand receives at most one snapshot, and subsequent requests skip superseded samples. A request cannot invoke management. Missing data remains unknown and invalid provider fixtures are rejected before they enter a shared snapshot. The publisher limits connections and frame sizes. Discovery validation probes use the same read-only TCP entry point. Their traffic is additional to streaming viewers.

A foreground daemon waits for its first viewer session. A local subscription or a second valid `next` on one TCP connection starts an ephemeral session. A one-shot discovery probe receives one snapshot. Once the session starts, a first valid `next` also qualifies a TCP connection to extend it. After the final qualifying viewer leaves, meshd stops sampling and allows a 500 ms reconnect grace plus one poll interval before exiting. A persistent daemon remains available for subsequent viewers.

LAN participants announce `_ndu-mesh._tcp.local` PTR, SRV, TXT and A records. The version and instance labels are provided as TXT. Participants publish records together on the selected IPv4 link. Remote data must match the advertisement, selected route and Mesh v1 frame limits. Normal shutdown sends a TTL-zero goodbye. The receiver expires unrefreshed routes after at most 15 seconds. If the data interface loses its selected address, the affected publisher closes, drops routes and reports degraded service while other selected links keep running. It checks interface presence at one-second intervals.

Tailnet discovery uses one locally configured numeric directory endpoint. The daemon binds its outbound connection to the selected source address. It sends a v1 NDJSON `participants` request carrying its own advertisement and accepts a bounded reply from that endpoint. The reply contains explicit participant advertisements and reachability flags, and cannot redirect the daemon. The candidate protocol permits IPv4 Tailnet-range endpoints when the selected address is also in that range, and permits loopback in isolated fixtures. The network's access control policy must still permit viewer access. A failed directory uses capped retries, keeps local IPC available and expires old routes. The daemon prefers a valid tailnet route when both discovery transports report the same installation. Conflicts remain visible instead of merging peers.

A network opt-in exposes the closed summary fields to eligible addresses on the selected scope. Mesh does not authenticate these streams. An on-scope host can read or spoof announcements and data. Opaque labels do not prove identity. This candidate generates new IDs when restarted, so the prior ID can remain visible until its route expires following an abrupt exit. Keep sharing within trusted, operator-approved networks.

## Controlled Linux evidence

Build with `cargo build --locked --bin meshd` and isolate Cargo and temporary directories. Reuse that build for test and workload commands. The explicit network fixtures in `tests/meshd_ipc.rs` start only inside a disposable network namespace:

```sh
unshare -Urn sh -ec '
  ip link set dev lo up multicast on
  ip route add 224.0.0.0/4 dev lo
  ip link add mesh-left type veth peer name mesh-right
  ip addr add 198.18.0.1/24 dev mesh-left
  ip addr add 198.18.0.2/24 dev mesh-right
  ip link set mesh-left up
  ip link set mesh-right up
  cargo test --offline --locked --test meshd_ipc -- --ignored --test-threads=1
'
```

Run the publisher measurement in a separate private Linux network namespace. It counts startup application and loopback traffic separately, then reports per-peer application bytes in both directions, loopback receive-byte delta for the whole run, daemon CPU time and sampled daemon RSS. A loopback receive delta counts each traversing packet once and includes TCP setup or retransmission within the measured interval. It is an aggregate interface counter and cannot attribute kernel overhead to each peer. Use `--known-extra-bytes` to verify that added traffic is visible.

```sh
unshare -Urn sh -ec '
  ip link set dev lo up
  python3 -B scripts/measure_meshd.py "$CARGO_TARGET_DIR/debug/meshd" --known-extra-bytes 1024
'
```

For the four-viewer workload, `--challenge` adds a fifth client that sends one request and stalls until it is reset mid-run. The same step removes a secondary fixture listener. The four healthy clients must keep receiving current snapshots. The aggregate byte counter includes the fifth client's TCP traffic. The script refuses this mode unless invoked in a different network namespace from the supplied baseline marker.

```sh
NDU_MESHD_BASE_NET_NS="$(readlink /proc/self/ns/net)" unshare -Urn sh -ec '
  ip link set dev lo up
  ip link add mesh-load type veth peer name mesh-load-peer
  ip addr add 198.18.0.1/24 dev mesh-load
  ip link set mesh-load up
  ip link set mesh-load-peer up
  python3 -B scripts/measure_meshd.py "$CARGO_TARGET_DIR/debug/meshd" --challenge --known-extra-bytes 1024
'
```

The measurement isolates the TCP publisher. Discovery packets and directory traffic are exercised by their separate controlled tests. P04/P08 own native headless operation, authenticated directory infrastructure decisions and approved fleet qualifications.
