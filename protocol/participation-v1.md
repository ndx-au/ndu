# M7 mesh participation contract 1

This local policy and status contract applies when M7 is qualified. [Mesh v1](README.md)
remains the wire contract. Alpha.6 retains its explicit opt-in behavior.
[P29–P31](../ROADMAP.md#m7--first-use-usability-and-automatic-mesh) implement provider
wiring, broker policy and operator surfaces against this contract.

## Policy and traffic

Evaluate policy before acquiring any broker resource. Administrative disable and
persistent user disable each block participation. A viewer's `--standalone`
blocks participation for that invocation in every other policy state. All three
still permit local sampling and local provider reads. An invocation blocked by
one of these rules must create no broker process, socket, lease, connection,
discovery request or announcement. Existing brokers and unrelated owners remain
under their own policy. Suite-wide disable withdraws traffic from brokers the
suite controls and prevents the next startup, including restoration and upgrade.

| Effective condition | Discovery and access | Publication |
| --- | --- | --- |
| Tailnet unavailable | Keep local operation and expose the reason | None |
| Tailnet route candidate | Use only the tailnet discovery channel and a bounded identity/route validation probe over the selected tailnet interface | None until validation succeeds |
| Validated tailnet route and access policy permits | Discover, listen and subscribe within the validated tailnet scope | Allowlisted summary over the validated route |
| Wrong interface, endpoint outside scope or denied access | Reject the route and discard its data. Revalidate any changed route before reuse | None |
| Identified LAN with approval for its current scope, route pending or rejected | Interface-bound LAN discovery and listening. Validate candidates and reject ineligible routes. | None on the pending or rejected route |
| Identified LAN with approval for its current scope and validated eligible route | Interface-bound LAN discovery, listening and subscriptions | Allowlisted summary over that validated route |
| Identified LAN with remembered refusal | Retain the refusal. Offer changes through mesh controls | None, including discovery |
| Unknown identifiable LAN, interactive | Ask once for this network before network activity. Save the answer for this scope | None until approval |
| Unknown identifiable LAN, headless | Keep LAN inactive | None, including discovery |
| Unidentifiable LAN | Keep LAN inactive and report why | None, including discovery |
| LAN changed or approval withdrawn | Stop discovery, listeners and delivery for the old scope. Evaluate the new scope separately | None for the old scope |

Use a stable, opaque local consent key that distinguishes the observed network.
An interface name, address range or tailnet membership alone cannot identify a
LAN. If reliable identification or any necessary route/interface validation
is lost, suspend activity for that scope. Approved LAN and validated tailnet
can coexist. Bind only to the selected eligible interface and address. Never
use public discovery, subnet sweeps, wildcard binds or forwarding. Probes
disclose only the data needed to establish scope and reachability. Re-evaluate
policy when network identity, validation or consent changes and tear down
connections and discard their cached frames before exposing the new scope.

## Projection and compatibility

Project from passive local observations by copying only validated measurements
with a valid age. Preserve zero and omit missing fields. Omit an entire provider
when no measured field is available in a publication. A consumer still accepts
an existing v1 provider object containing only `age_ms` and treats it as
unavailable. Ops Man consumes summaries. It publishes no provider object.
The wire allowlist is exactly the [closed mesh v1 schema](schema/summary.schema.json).

| Provider | Allowed fields |
| --- | --- |
| Ops Mon | `age_ms`, `cpu_percent`, `memory_available_bytes` |
| Resource Cop | `age_ms`, `pressure` within the v1 vocabulary or the [pressure extension](telemetry.md#pressure-extension-v2) |
| Sleepi | `age_ms`, `awake`, `asleep` |

Use a stable opaque UUID peer label per installation and permitted scope.
Correlate routes when their labels match within a scope. Never join identities
across scopes using local device identifiers. Session identifiers rotate when
a publisher restarts or changes scope. Keep raw hostnames, addresses, usernames,
process details, service IDs, paths, config, credentials, events, incident
payloads and commands out of publication. Reject unsolicited private fields on
receipt. Only local operator views may display private diagnostics.

Use mesh version 1 and the existing [optional capabilities](subscription.md).
A capability acknowledgement means that the endpoint supports the interface.
Unsupported optional capabilities degrade independently. Unsupported major
versions and malformed frames fail closed. Preserve full snapshot replacement,
strict sequence per session, duplicate rejection, monotonic freshness,
bounded retry with jitter, the raw and decoded size limits, and one latest
frame per subscriber. The v1 five-second sample interval and 15-second/60-second
staleness and expiry thresholds remain in force. This specification introduces
no wire fields, capability names or changes to existing fixture hashes. New wire
metrics require a separate versioned compatibility change.

## Local status

`ndu mesh status --json` and the viewer diagnostics use local status contract
`version: 1`. Use the same state distinctions for human and machine output.
Report effective policy, reason, broker owner and persistence, eligible scopes,
listening state, routes and their telemetry, and local provider status
independently. Route presence and transport validation are insufficient evidence
of a measurement.

| Domain | Values and observations |
| --- | --- |
| Local | `available` when local sampling operates, `warming` while awaiting an initial rate, `unavailable` with a diagnostic reason when missing |
| Broker | `stopped`, `starting`, `running`, or `degraded`; include owner class and persistence when known |
| Listening | `inactive` or `active` per scope, with a reason for an expected listener that failed |
| Discovery | `candidate`, `validated`, or `rejected` per route |
| Provider or metric | `warming`, `reporting`, `stale`, or `unavailable` independently per source. Include age for readings, retain measured zero, and omit value when there is no measurement or it expired. Explicit local warmup evidence is required for `warming`. |
| Peer aggregation | `reporting` requires at least one fresh measured field. `stale` requires a retained stale measurement and no fresh measurement. Report `unavailable` with the reason if no reading is usable. |

Example human output: “Local CPU 0% · mesh running (ephemeral) · tailnet
listening · 1 validated peer · peer CPU unavailable (empty provider).”

```json
{
  "version": 1,
  "policy": {"effective": "automatic", "reason": "tailnet-validated"},
  "local": {"state": "available", "cpu_percent": {"state": "reporting", "value": 0, "age_ms": 20}},
  "broker": {"state": "running", "owner": "ephemeral", "persistent": false},
  "scopes": [{"kind": "tailnet", "listening": "active"}],
  "peers": [{
    "peer": "11111111-1111-4111-8111-111111111111",
    "scope": "tailnet",
    "discovery": "validated",
    "telemetry": {"state": "unavailable", "reason": "empty-provider"}
  }]
}
```

## Broker ownership and controls

| Event | Required transition and evidence |
| --- | --- |
| Eligible Linux systemd user manager or macOS launchd user domain | Start or reuse a compatible managed user broker. Show manager, ownership and persistence. Viewer exit leaves it running. |
| Manager absent or unusable | Record why and fall back to one user-scoped ephemeral broker. |
| Concurrent viewers | Serialize acquisition. Reuse one endpoint and sampler. Acquire one lease per viewer and release a lease on exit or disconnect. |
| Last ephemeral lease leaves | Stop only the broker owned by those leases, close listeners, and remove its socket and transient state. A concurrent acquire either retains it or starts a new instance after teardown. |
| Existing compatible broker or unit | Reuse without transferring its ownership. Legacy, edited, foreign and other-user units are never overwritten, stopped or removed by viewer exit or migration. Surface an incompatible endpoint as a conflict. |
| Opt-out | Withdraw network activity and prevent reactivation. Release owned transient resources and stop or disable only suite-managed units. For a foreign or edited broker, stop using it and disclose that the owner controls its separate listeners. |
| Upgrade or rollback | Preserve disable, LAN decisions, existing profiles and ownership. Update only compatible suite-owned unedited units and verify their effective state. Report unit conflicts. Restore prior owned unit/version state on rollback. Report legacy behavior when rolling back before this contract. |

The suite controls are `ndu mesh status [--json]`, `ndu mesh peers [--json]`,
`ndu mesh disable`, `ndu mesh enable`, and
`ndu mesh lan allow|deny|forget [SCOPE]`. Enabling removes the user override
and returns to automatic policy, subject to administrative disable and existing
scope decisions. LAN controls act on an identifiable current scope or a saved
opaque scope shown by status. A remembered allow can be revoked by denying or
forgetting it. Forgetting returns that scope to undecided. Headless callers may
change persistent policy explicitly through controls. Ordinary headless
viewers never infer approval. A standalone viewer neither changes persistent
policy nor acquires a broker lease.

## Replay the examples

Run `cd protocol && python3 -B -m unittest discover -p 'test_*.py'`.
The [local contract vectors](participation-v1-vectors.json) cover state and
policy without starting a broker. Each negative control changes the observed
result for the same input and is rejected by the passing example's equality
check. The projection check also sends the permitted and private-field examples
through the existing v1 decoder. Existing fixture and hash checks run alongside
these additions. An installed implementation still needs the live process,
route and wire checks in its own qualification.
