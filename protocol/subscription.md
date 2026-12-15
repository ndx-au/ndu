# Mesh v1 · Local subscription API and capability negotiation

This specification defines the local IPC subscription contract and stateless capability negotiation for Mesh v1.

## Local IPC socket

- Path: `${XDG_RUNTIME_DIR}/ndu/meshd.sock`
- Directory mode: `0700`
- Socket mode: `0600`
- Missing `XDG_RUNTIME_DIR`: When `XDG_RUNTIME_DIR` is unset or empty, a listener MUST refuse to start. There is NO `/tmp` fallback.
- Binding restriction: The listening address is never `0.0.0.0`, `::`, an empty host, or a wildcard.

P03 owns the listening socket implementation. This contract defines the address, permissions, and message shapes.

## Request shape

Every request is a single UTF-8 JSON object (maximum 16384 UTF-8 bytes) with `additionalProperties: false`:

- `version`: integer constant `1`.
- `op`: `"subscribe"`, `"unsubscribe"`, or `"status"`.
- `client`: lowercase UUID string matching `^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$` (length 36). Any UUID version nibble is legal. The value is an opaque label, **not** authentication or proof of identity.
- `capabilities`: array of 1 to 16 unique strings. Each string matches `^[a-z0-9.-]+$` and has length 1 to 64.

## Closed capability vocabulary

| Capability | v1 result |
| --- | --- |
| `ops-mon.sample` | `supported` |
| `ops-mon.process` | `unsupported` |
| `ops-mon.network` | `unsupported` |
| `ops-mon.io` | `unsupported` |
| `resource-cop.pressure` | `supported` |
| `resource-cop.journal` | `unsupported` |
| `resource-cop.admission` | `unsupported` |
| `resource-cop.governor` | `unsupported` |
| `resource-cop.capacity` | `unsupported` |
| `sleepi.aggregate` | `supported` |
| `sleepi.wait` | `unsupported` |
| `sleepi.action` | `unsupported` |
| `ops-man.inspect` | `supported` |
| `ops-man.command` | `unsupported` |
| `command` | `unsupported` |

`ops-man.inspect` means a consumer may read a v1 summary. It does not add an `ops-man` provider to the telemetry frame.

## Accept result

Canonical JSON (`sort_keys=True`, compact separators `(",", ":")`) followed by one trailing `\n`, exit `0`:

- `decision`: `"accept"`
- `reason`: `null`
- `op`: `"subscribed"`, `"unsubscribed"`, or `"status"` (`subscribe` becomes `subscribed`, `unsubscribe` becomes `unsubscribed`, `status` stays `status`)
- `client`: the request `client` UUID
- `results`: object mapping each requested capability to `"supported"` or `"unsupported"`

Requesting `command` or `ops-man.command` inside a legal `subscribe` request is accepted with `"unsupported"` in `results`. The negotiator never emits a command payload.

## Reject result and failure rules

Exit `2`, empty stdout, stderr exactly `reason=<code>\n`.

Rejection codes and rules:

- `unknown-version`: `version` is missing or not integer `1` (including `"1"`, `2`, or boolean `true`).
- `duplicate-id`: duplicate JSON keys anywhere in the payload, or duplicate capability names in `capabilities`.
- `malformed`: invalid UTF-8, BOM, NUL byte, invalid JSON, trailing junk or a second JSON value, wrong container/field types, unknown `op` (not an action), unknown capability outside the closed vocabulary, invalid `client` UUID, empty `capabilities`, or additional properties.
- `unbounded`: UTF-8 payload longer than 16384 bytes, `capabilities` array longer than 16 items, or a capability string longer than 64 characters.
- `command`: `op` is a command/action request (`command`, `shell`, `forward`, `wake`, `stop`, `cancel`, `rpc`).
