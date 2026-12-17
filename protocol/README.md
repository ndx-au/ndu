# Mesh v1 · proposed interoperability contract

This draft is the shared starting point for parallel agents. Pin examples by revision in each consumer's tests. NDU owns schema evolution and publishes compatibility vectors. A mock pass never establishes live compatibility.

## Normative specifications, schemas, and tools

- [subscription.md](subscription.md) — Local IPC subscription API, socket permissions, and closed capability vocabulary
- [telemetry.md](telemetry.md) — Telemetry transport, identity, `age_ms` freshness, backoff formula, and failure classes
- [COMPATIBILITY.md](COMPATIBILITY.md) — Version negotiation, reset/full-snapshot rules, privacy, and P07 wire-budget rationale
- [schema/](schema) — JSON Schemas (`subscription.schema.json`, `subscription-result.schema.json`, `summary.schema.json`) and [schema/limits.json](schema/limits.json)
- [fixtures/](fixtures) — Golden valid/invalid vectors ([fixtures/index.json](fixtures/index.json)) and adapter fixtures
- [SHA256SUMS](SHA256SUMS) — Immutable SHA-256 manifest for all schemas, examples, and fixtures
- [negotiate.py](negotiate.py) — Stateless subscription capability negotiator
- [fake_peer.py](fake_peer.py) — Deterministic fake peer and 8-peer `<= 512` B/s budget simulation
- [decode.py](decode.py) — Python reference decoder (paired with Rust `mesh-decode`)
- [adapters.py](adapters.py) — Read-only fixture adapters for `ops-mon`, `resource-cop`, `sleepi`, and `ops-man`

- [participation-v1.md](participation-v1.md) — M7 local policy, status and ownership contract; mesh v1 wire format remains unchanged

## Historical lifecycle and trust

No listeners, announcements or peer traffic on ordinary invocation or installation. An explicit `--mesh` on Ops Mon or Ops Man acquires a local subscription and starts one user-scoped meshd if needed. Other tools can join through explicit passive export. Concurrent clients share one sampler per host. Stop ephemeral listeners after the last subscriber exits, including crashes. Explicit `meshd enable` permits headless persistence. `meshd disable` withdraws it. `meshd stop` stops sharing. Expose `meshd status` and `meshd peers` with JSON equivalents, selected interfaces and degraded reasons.

Separate owner-only local IPC from network publication. No inbound RPC, forwarding, shell, provider command, arbitrary field, URL or path. Local adapters invoke fixed passive entry points only. Preserve existing provider daemons. Streams require no application login. Treat advertisements, identities and telemetry as untrusted. Anyone with network reachability could read or spoof a summary. Require explicit interface permission before sharing, never wildcard bind, and show exposure before first use. Withdraw on loss of permission. No public internet discovery.

Use LAN mDNS/DNS-SD on approved links and an independent, opt-in tailnet advertisement directory limited to participating nodes. No subnet sweeps. Tailnet policy must permit the connection. Deduplicate by opaque installation ID, prefer one transport, show conflicts, expire stale peers and tolerate absence of either network. IDs are labels, never proof of identity. Reject unexpected endpoints and redirects. Document reset and privacy implications.

## Frame and failure semantics

Draft UTF-8 JSON example in [examples/summary.json](examples/summary.json). Each provider has independent freshness and availability. Report only aggregate counters. Missing means unknown, never zero. No hostnames, addresses in payloads, process names, argv, tokens, paths, journals, service names, raw logs or environment. Reject unknown fields before exposure. Consumers reject unsupported major versions, invalid units, nonfinite numbers, oversized or malformed frames. Sequence increases within a session. Discard duplicates and stale frames. New sessions reset sequence. Use local monotonic time for expiry.

Initial test targets are a 16 KiB frame ceiling, one latest frame per subscriber, five-second samples, stale after three missed intervals, expiry after twelve and capped reconnect backoff with jitter. Test eight simulated peers with one stalled and one malformed peer. Require no extra sampler per viewer, no unbounded queues and no surviving ephemeral workers. Preserve Ops Mon's existing performance budgets and report daemon overhead separately. Finalize transport, capabilities, schema, limits and version negotiation in NDU P02 before claiming production compatibility.
