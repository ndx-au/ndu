# 0002 · Keep meshd sampling in the local event loop

An explicit `meshd run` owns the user's Unix socket and one passive sampling clock. Each viewer negotiates on its own socket. One read pass produces a shared latest snapshot, filtered to each viewer's negotiated scope. One poll loop owns IPC, sampling and signal-driven cleanup. A viewer never launches another sampler or invokes a provider process.

A local client sends NDJSON and receives one NDJSON negotiation result. After `subscribed`, the same connection receives summary frames until `unsubscribe` or disconnect. A rejection writes a single `reason=<code>` line and closes the connection. An unsupported action capability cannot grant access to provider data. Commands cannot be sent over the subscription contract.

The socket path is `${XDG_RUNTIME_DIR}/ndu/meshd.sock`. The daemon rejects unsafe runtime paths, uses a lock that survives process restarts, verifies the peer UID and removes only the endpoint it bound. The owner-only lock file remains in the runtime directory between runs so competitors continue to lock one inode. The local reactor accepts up to 32 connections. Initial request parsing and a partial write have two-second deadlines.

Each viewer retains at most one unfinished write. A new snapshot is offered only after the socket's queued output has drained. If a write cannot start, the next offer uses the latest snapshot. A viewer may finish reading one already committed frame. It then resumes from current data. Missing or invalid provider input remains unknown. For tests, `--fixture-dir` reads passive `ops-mon.json`, `resource-cop.json` and `sleepi.json` snapshots from a disposable directory. Live adapters remain separate from this fixture interface.

Ephemeral operation stops sampling as soon as the final viewer disconnects, and tears down the process and socket within a 500 ms reconnect grace plus one poll interval under normal operating conditions. The lock file contains no PID or provider data. SIGTERM and SIGINT use the same event-loop cleanup. A hard kill may leave a stale Unix socket, which the next instance can recover.
