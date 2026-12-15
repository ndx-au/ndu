# Mesh v1 · Compatibility notes and wire-budget rationale

This document defines the compatibility rules, failure semantics, privacy model, and P07 transport-budget rationale for Mesh v1.

## Version negotiation and closed capability vocabulary

- Every subscription request and telemetry frame requires integer `version: 1`. Unsupported majors (e.g., `2`, `"1"`, `true`, or missing `version`) fail closed with `reason=unknown-version` (exit `2`, empty stdout).
- Subscription negotiation ([subscription.md](subscription.md)) uses a closed 15-item capability vocabulary. Unknown capability names fail closed with `reason=malformed`.
- Command or action requests (`op` in `command`, `shell`, `forward`, `wake`, `stop`, `cancel`, `rpc` on subscriptions, or `cmd`/`command`/`op` fields on telemetry frames) fail closed with `reason=command`. Requesting `command` or `ops-man.command` inside a legal `subscribe` request returns `"unsupported"` in `results` without emitting any command payload.

## Sequence reset and full-snapshot semantics

- Each telemetry frame carries `peer` (installation UUID), `session` (process/connection UUID), and `seq` (`0..9007199254740991`). Never wrap a sequence number within a session.
- Within a `session`, only strictly increasing `seq` values advance state. Equal `seq` with byte-identical payload is a duplicate (discarded once); equal `seq` with a different payload rejects the stream with `reason=duplicate-id`. Lower `seq` is discarded as stale.
- A new `session` UUID resets the `seq` high-water mark to the first observed sequence and replaces the entire prior snapshot. Publishers start at `seq=0`. A previously retired session cannot become current again.
- Subscribers retain at most one latest frame per peer (`max_queue_depth = 1`). When a subscriber stalls, a new snapshot replaces the held frame. Sequence gaps require no retransmission. Reconnect clears any queued old-session data.

## Monotonic `age_ms` freshness across providers

Publishers measure each provider’s elapsed time from its most recent observation using a monotonic clock. The separate provider ages in a frame can differ. Receivers evaluate each age against [schema/limits.json](schema/limits.json), and a live view adds monotonic time since local receipt while waiting for a successor.

- `0 <= age_ms <= 15000`: `fresh`
- `15000 < age_ms <= 60000`: `stale` (values remain visible but marked not fresh)
- `60000 < age_ms <= 86400000`: `expired` (provider measurements treated as unknown / `{}`)
- `age_ms > 86400000`: `unbounded` (rejected)
- `age_ms < 0` or non-integer: `bad-unit` (rejected)

Missing providers and omitted measurements remain absent/unknown and are never coerced to `0` or `"normal"`.

## Raw and decoded limits

The Mesh v1 decoders limit each raw UTF-8 frame to `max_frame_bytes = 16384` bytes before parsing. One final NDJSON line feed is excluded. The decoded tree is charged eight bytes for every scalar, object, array or object key, plus the UTF-8 byte length of each decoded string and key. Its total must be at most `max_decoded_bytes = 4096`. The root starts at depth zero and a key, value or array entry increases depth by one, up to `max_decoded_depth = 32`. These charges are identical across implementations and independent of native object sizes, string escaping and raw whitespace. A frame that exceeds any of these limits fails with `reason=oversized` and no output. The P02 standalone subscription negotiator retains its original `unbounded` response for its request byte limit.

The decoders check raw length and UTF-8 first, then bound structural depth before parsing JSON. After parsing a JSON object without duplicate keys, they check its decoded byte charge before interpreting `version` or validating fields. An object with both an unsupported version and excess depth or decoded byte charge reports `oversized`. Brackets, braces, and escaped quotes inside strings do not contribute structural depth.

Normalized decoder output preserves the integer or floating-point representation of accepted measurements. A finite fractional value uses its shortest round-trip representation. Nonzero magnitudes below `0.0001` use a lowercase `e` with a negative exponent of at least two digits, such as `1e-07`. The output retains a decimal point for integral floating-point values, including signed zero.

The format carries neither a compression nor a delta capability. A compressed-input experiment must bound decompression before passing the resulting JSON to the decoder. The v1 receiver only accepts plain UTF-8 JSON.

The [versioned fixture index](fixtures/index.json) identifies all seven P07 scenarios. Its structural expansion vector uses a compact JSON array of small numbers whose decoded charge exceeds 4096 bytes. The 4096-byte boundary fixture reaches ordinary field validation and the 4097-byte fixture is rejected by the decoded limit.

## Privacy, untrusted peers, and UUID-as-label

- `client`, `peer`, and `session` UUIDs are opaque labels, **not** authentication or proof of identity.
- Frames contain no signatures, tokens, hostnames, IP addresses, paths, argv, journals, service names, or raw logs.
- Any property outside the closed schema (except command keys, which reject as `command`) fails closed with `reason=private-field`. Frames are never redacted and forwarded.

## P07 encoding comparison and wire-budget rationale

[fake_peer.py](fake_peer.py) uses a virtual clock with seed 42, eight peers, a 600-second window and a 5-second cadence. Six peers deliver one frame per interval, one experiences a 90-second outage, and one sends only malformed frames. A delivered frame counts only when its decoded peer, session and sequence identify the latest scheduled sample. The report counts unexpected deliveries separately to expose replay or a substituted sample even when the wire message count stays unchanged. It counts serialized application bytes in both directions. Healthy-peer comparisons include discovery probes and announcements every 30 seconds plus ping and pong at each sample. The stalled peer also contributes its actual simulated reconnect attempts to the per-peer ledger. The initial subscription exchange totals 344 bytes per peer (156 outbound, 188 inbound) and is separate from the steady-state window. Network, transport, encryption and live discovery overhead require the later socket trials.

| Encoding | Average telemetry frame bytes | Maximum healthy-peer B/s |
| --- | ---: | ---: |
| Persistent compact NDJSON | 307.08 | 71.217 |
| Per-frame zlib level 6 with 4-byte length prefix | 222.93 | 54.465 |
| NDJSON merge patch against the immediately preceding frame | 106.77 | 31.153 |

The zlib comparison caps per-frame expansion and verifies byte-for-byte round trips. The delta comparison sends a full first frame, includes all changes and deletions, and reconstructs each sampled frame. Deltas rely on the preceding state, so loss or a restart requires an explicit baseline reset. Compression requires extra framing, dependency and bounded expansion handling.

Mesh v1 uses persistent compact NDJSON. The measured maximum leaves 440.783 B/s (86.1%) of the provisional 512 B/s target on this application-level workload. Full frames are self-contained, allowing receivers to resume from the latest snapshot after a sequence gap or reconnect. No budget change is needed.

## Pinning by sibling consumers

Sibling repositories (`ops-mon`, `resource-cop`, `sleepi`, `ops-man`) pin `protocol/` by git commit SHA and verify [SHA256SUMS](SHA256SUMS) (`(cd protocol && sha256sum -c SHA256SUMS)`). Do not modify [examples/summary.json](examples/summary.json) (`fafb32a6a7b526ab48c2dd40fca45ab797d0aff627081de5e41af97626c4adf5`).
