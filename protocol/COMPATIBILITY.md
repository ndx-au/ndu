# Mesh v1 · Compatibility notes and wire-budget rationale

This document defines the compatibility rules, failure semantics, privacy model, and P07 transport-budget rationale for Mesh v1.

## Version negotiation and closed capability vocabulary

- Every subscription request and telemetry frame requires integer `version: 1`. Unsupported majors (e.g., `2`, `"1"`, `true`, or missing `version`) fail closed with `reason=unknown-version` (exit `2`, empty stdout).
- Subscription negotiation ([subscription.md](subscription.md)) uses a closed 15-item capability vocabulary. Unknown capability names fail closed with `reason=malformed`.
- Command or action requests (`op` in `command`, `shell`, `forward`, `wake`, `stop`, `cancel`, `rpc` on subscriptions, or `cmd`/`command`/`op` fields on telemetry frames) fail closed with `reason=command`. Requesting `command` or `ops-man.command` inside a legal `subscribe` request returns `"unsupported"` in `results` without emitting any command payload.

## Sequence reset and full-snapshot semantics

- Each telemetry frame carries `peer` (installation UUID), `session` (process/connection UUID), and monotonic `seq` (`0..9007199254740991`).
- Within a `session`, only strictly increasing `seq` values advance state. Equal `seq` with byte-identical payload is a duplicate (discarded once); equal `seq` with a different payload rejects the stream with `reason=duplicate-id`. Lower `seq` is discarded as stale.
- A new `session` UUID resets the `seq` high-water mark to the new session's starting `seq` and delivers a full snapshot.
- Subscribers retain at most one latest frame per peer (`max_queue_depth = 1`). Backlogs are never replayed after a stall or reconnect.

## Monotonic `age_ms` freshness across providers

Freshness is evaluated solely from each provider's `age_ms` against [schema/limits.json](schema/limits.json) (no wall-clock dependency):

- `0 <= age_ms <= 15000`: `fresh`
- `15000 < age_ms <= 60000`: `stale` (values remain visible but marked not fresh)
- `60000 < age_ms <= 86400000`: `expired` (provider measurements treated as unknown / `{}`)
- `age_ms > 86400000`: `unbounded` (rejected)
- `age_ms < 0` or non-integer: `bad-unit` (rejected)

Missing providers and omitted measurements remain absent/unknown and are never coerced to `0` or `"normal"`.

## Privacy, untrusted peers, and UUID-as-label

- `client`, `peer`, and `session` UUIDs are opaque labels, **not** authentication or proof of identity.
- Frames contain no signatures, tokens, hostnames, IP addresses, paths, argv, journals, service names, or raw logs.
- Any property outside the closed schema (except command keys, which reject as `command`) fails closed with `reason=private-field`. Frames are never redacted and forwarded.

## P07 encoding comparison and wire-budget rationale

Measured in [fake_peer.py](fake_peer.py) (`--seed 42 --peers 8 --duration-s 600 --cadence-s 5`: 6 healthy peers, 1 stalled peer, 1 malformed peer over 10 minutes at 5 s cadence):

| Metric | Measured value | Budget target |
| --- | --- | --- |
| Startup handshake (separate from steady state) | `366` bytes/peer | Reported separately |
| Compact NDJSON average frame size | `307.08` bytes | `<= 16384` bytes/frame |
| Zlib-compressed average frame size | `219.26` bytes | — |
| Delta-encoded average frame size | `22.08` bytes | — |
| Compact NDJSON steady-state wire rate (both directions) | `63.417` B/s max healthy peer | `<= 512` B/s |

**Decision:** Mesh v1 selects **persistent compact NDJSON** as the simplest encoding that meets the `<= 512` B/s provisional target (~87.6% headroom), avoiding stateful delta-sync complexity and compression overhead while keeping every frame self-contained for latest-only delivery and immediate session recovery.

## Pinning by sibling consumers

Sibling repositories (`ops-mon`, `resource-cop`, `sleepi`, `ops-man`) pin `protocol/` by git commit SHA and verify [SHA256SUMS](SHA256SUMS) (`(cd protocol && sha256sum -c SHA256SUMS)`). Do not modify [examples/summary.json](examples/summary.json) (`fafb32a6a7b526ab48c2dd40fca45ab797d0aff627081de5e41af97626c4adf5`).
