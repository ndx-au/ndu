# Can two fresh installations see one another?

## Automatic participation controls

Normal installation starts or reuses a suite-managed systemd user service on
Linux or LaunchAgent on macOS when the user service manager is available.
A compatible tailnet can provide discovery automatically. On an identifiable
LAN, the installer asks whether to share the suite's read-only measurements
with compatible peers. The answer applies only to that LAN. An installer
without a foreground terminal leaves the decision undecided. An unavailable
manager leaves broker acquisition to the viewer.

- `ndu mesh status` shows broker ownership, listening scopes and any saved LAN decisions.
- `ndu mesh peers` shows discovery and telemetry state. Both commands accept `--json`.
- `ndu mesh lan allow`, `deny` and `forget` act on the current identifiable LAN.
  Append a saved scope from status to act on it while on another network.
- `ndu mesh disable` and installer `--standalone` persistently opt out.
  `ndu mesh enable` restores automatic policy and keeps existing LAN decisions.
  `NDU_MESH_DISABLED=1` blocks participation while set.
- `--binaries-only` skips service changes and optional skills.
- `ndu doctor` includes mesh readiness alongside the suite installation checks.

## Alpha.6 baseline

**Blocked on alpha.6.** Accepting the optional Linux user service starts a local broker. It does not configure network discovery or supply a live Ops Mon sample. Two people can follow the installer successfully and still have no fleet view.

## What the operator gets

| Action | Actual result |
| --- | --- |
| Install binaries only | `meshd status --json` reports disabled. Ordinary Ops Mon samples locally. |
| Accept the installer's mesh offer | The [service definition](../../src/mesh_unit.rs) uses `meshd run --persistent`. Only same-user local clients can connect. |
| Open `ops-mon --mesh` | The viewer subscribes to an existing local socket. It does not start a broker or discover other machines. |
| Configure a listener and discovery manually | Discovery can identify and probe routes. A validated route alone does not deliver remote metrics to the viewer. |

## Reproduction and control

A simulated operator used the public alpha.6 Linux x86-64 binaries with fresh HOME and private XDG_RUNTIME_DIR. We ran the service command directly, without changing systemd or exposing a network port. The initial status was disabled. Once started, `meshd peers --json` returned:

```json
{"interfaces":[],"peers":[],"persistent":true,"state":"running"}
```

Using the [local subscription protocol](../../tests/meshd_ipc.rs), request `ops-mon.sample` on the user socket. Below are the relevant fields from successive responses.

```text
subscribed   ops-mon.sample = supported
seq 0        providers = {}
seq 1        providers = {}
```

Stop the isolated process. Repeat with `--fixture-dir` pointing at a directory containing `ops-mon.json` with `{"age_ms":123,"cpu_percent":44.5}`. Both frames then contained 44.5 percent CPU and the age advanced from 123 to 5136 ms. This proves the subscription transported test data. It did not measure real CPU.

The [sampler](../../src/bin/meshd/sampler.rs) reads fixture files and optional Resource Cop ingress. Nothing in the default service supplies live Ops Mon observations. The [network probe](../../src/bin/meshd/network.rs) records validation state. The [local publishing loop](../../src/bin/meshd/local.rs) sends its sampler's snapshot to subscribers. We inspected this code after the trial. We did not run a physical two-host trial or qualify LAN or tailnet delivery.

## Proposed first-use experience

1. Keep normal installation local. Ask about the outcome, e.g. **Share read-only metrics with other NDU machines?** Describe what is visible, who can see it and how to stop. Keep sharing off until explicitly chosen. Show the service details after the choice.
2. Make `ops-mon --mesh` start or reuse a session automatically. Show local live data immediately. With no peers, show the chosen scope, what is missing and one next action. Leave addresses, ports and directory settings to advanced configuration. Never silently publish to every interface.
3. Separate listening, discovery and live data in the UI. For example, show “2 discovered · 1 reporting · 1 stale” with sample ages. Treat an empty provider as unavailable. Never draw zero utilization for a missing value.
4. Allow session-only use without permanent installation. On exit stop only a session owned by this viewer after its last subscriber leaves. Respect existing persistent services.

## Acceptance trial

Use two fresh installations on a controlled link, no fixture files or hand-written profiles. After explicit sharing consent on the publisher and a single viewer command, show the correct second host with real changing CPU and memory. Verify the measurements against that host independently. Interrupt the link, check stale age and automatic recovery, then withdraw consent and confirm publication stops. Repeat with the publisher opted out and verify that no data is shared. Record time to first useful frame, operator choices and bytes transferred. Test LAN and tailnet separately.
