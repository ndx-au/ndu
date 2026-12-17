# Mesh v1 · Telemetry transport, freshness, and identity

This specification defines the Mesh v1 telemetry frame format, transport framing, identity and sequence semantics, `age_ms` freshness rules, reconnect backoff formula, and fail-closed failure classes.

## Transport

- One UTF-8 JSON object per frame. Streams are NDJSON: each frame is a single line ending in `\n`.
- The raw limit is `16384` UTF-8 bytes, excluding one trailing NDJSON `\n`. The decoded tree budget is `4096` bytes and its maximum depth is 32. See [the byte-counting rules](COMPATIBILITY.md#raw-and-decoded-limits). Size and depth limits take precedence over an unsupported version.
- Reject a UTF-8 BOM (`0xEF 0xBB 0xBF`), any NUL byte (`0x00`), non-UTF-8 bytes, a second JSON value on the same line, and trailing junk.
- Retain one latest frame per subscriber. Backlogs are never replayed after a stall or reconnect.

## Identity and sequence semantics

- `peer` and `session` are lowercase UUID labels matching `^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$` (length 36). They are opaque labels, **not** authentication. The schema has no signature, token, or key field.
- `seq` is an integer from `0` through `9007199254740991` (`2^53 - 1`).
- Within one `session`, a later frame is applied only when its `seq` is strictly greater than the last applied `seq`. A new `session` value resets that high-water mark and replaces the full snapshot. Discard frames from retired sessions.
- An equal `seq` with a byte-identical payload is a duplicate: deliver once and discard the repeat.
- An equal `seq` with a different payload, or the same `peer` with two different payloads in one batch, is `duplicate-id` (reject; do not keep the last writer).
- A lower `seq` within the same `session` is discarded as stale and is not a second delivery.

## Freshness and missing-as-unknown

Freshness is computed solely from each provider's `age_ms` and `protocol/schema/limits.json` (no wall clock):

- Sample interval: `5000` ms.
- **Fresh**: `0 <= age_ms <= 15000`.
- **Stale**: `15000 < age_ms <= 60000`. Values stay visible and are marked not fresh.
- **Expired**: `60000 < age_ms <= 86400000`. Treat that provider's measurements as unknown.
- `age_ms < 0` or non-integer `age_ms` is `bad-unit`; `age_ms > 86400000` is `unbounded`.
- A missing provider key means that provider is unknown. It does **not** mean `0`.
- A present provider object requires integer `age_ms`. Other measurement keys may be absent; an absent measurement is unknown, **not** `0`. A present `0` is a real zero.

## Closed frame fields

Every frame object has `additionalProperties: false`:

- Required top-level keys: `version` (integer constant `1`), `peer`, `session`, `seq`, `providers`.
- `providers` keys are restricted to `ops-mon`, `resource-cop`, and `sleepi` (`ops-man` is not a provider key).
- `ops-mon`: required `age_ms`; optional `cpu_percent` (finite number `0`..`100`) and `memory_available_bytes` (integer `0`..`9007199254740991`).
- `resource-cop`: required `age_ms`; optional `pressure` (enum `["normal"]` only).
- `sleepi`: required `age_ms`; optional `awake` and `asleep` (integers `0`..`1000000`).

All numeric limits are sourced from [schema/limits.json](schema/limits.json).

## Reconnect backoff

- Attempt counter starts at `0`.
- Uncapped/capped delay ceiling: `delay = min(60000, 1000 * 2^attempt)` milliseconds.
- Seeded jitter selects a deterministic integer in the inclusive range `[delay // 2, delay]`.
- The same seed always yields the exact same sequence. No delay exceeds `60000` ms.

## Failure classes

1. `unknown-version`: `version` missing, not an integer, or not `1`.
2. `duplicate-id`: duplicate JSON keys, conflicting duplicate `seq` or `peer` payloads.
3. `malformed`: truncated JSON, wrong container/field types, non-UTF-8, BOM, NUL, trailing junk, missing required fields.
4. `oversized`: raw frame or decoded tree exceeds its byte or depth limit. The raw limit is checked before decoding.
5. `unbounded`: field exceeds its value or length limit, such as `age_ms > 86400000`.
6. `private-field`: any property outside the closed field set, including `hostname`, `host`, `address`, `ip`, `path`, `argv`, `token`, `secret`, `journal`, `service`, `service_name`, `env`, `environment`, `pid`, `url`, `port`, `cmdline`, `log`, `filename`, `username`, and `cmd`. Reject the whole frame; never redact and forward.
7. `bad-unit`: `cpu_percent` outside `0..100`, numeric string, `NaN`, or `Infinity`; `memory_available_bytes` not an integer byte count; `pressure` outside `["normal"]`; negative counters or negative/non-integer `age_ms`.
8. `command`: a `cmd`, `command`, or `op` action field on a frame.

### Pressure extension v2

Automatic broker probes request `nxt2\n` once per connection. The response retains
the version 1 envelope and allows three additional Resource Cop pressure values.
Only this extension and the local `ops-man.inspect` subscription use the expanded
vocabulary. Ops Man already understands these values. A legacy broker's
`reason=malformed` response switches that route instance back to `next\n`.
Invalid summaries never trigger downgrade. Manual probes default to v1.

| Private observation | Extended pressure | Legacy pressure |
| --- | --- | --- |
| below_advisory | normal | normal |
| advisory | elevated | omitted provider |
| containment | high | omitted provider |
| emergency | critical | omitted provider |
| unknown or expired | omitted provider | omitted provider |

Original `next\n` and provider-specific subscriptions retain the original
vocabulary. Downgrading preserves other providers and never fabricates normal
pressure. No incident details or control fields are transmitted.
