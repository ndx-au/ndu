# Phase Fix Ledger — P30

- **Phase:** P30 · Automatic discovery and broker lifecycle
- **Pass:** 1
- **Reviewed UTC:** 2026-12-16T14:45:49Z
- **Reviewed revision:** `7fe1ca58990a96569b7b562327cee3711b35d4c5` (local `main`)
- **Verdict:** `NEEDS_FIXES`
- **Summary:** 3 open · 0 verified fixed · 0 regressed

| Slice | Issue | GitHub state | Status | Evidence |
| --- | --- | --- | --- | --- |
| P30-S01 | [#179](https://github.com/ndx-au/ndu/issues/179#issuecomment-7774630675) | Open | Partial | Isolated Linux LAN approval, refusal, scope change and active stream withdrawal |
| P30-S02 | [#180](https://github.com/ndx-au/ndu/issues/180#issuecomment-7774630641) | Open | Partial | Simulated Linux manager, manual broker survival and standalone Ops Mon socket audit |
| P30-S03 | [#181](https://github.com/ndx-au/ndu/issues/181#issuecomment-7774630627) | Open | Blocked | Integrated gate needs both slices and traffic controls |

## Open findings

- [ ] **F01** (Major) · **P30-S01** · Pass 1. Follow [installer retest](docs/ux/installer-retest.md) and [installed consent](docs/ux/provider-consent.md). The controlled network admitted only its approved LAN and closed an existing stream within 101 ms of denial. Finish the controlled validated tailnet and unavailable, stopped and unvalidated controls through both plain viewers. Exercise unidentified and noninteractive LAN, installed `lan forget` and manual profiles.
- [ ] **F02** (Major) · **P30-S02** · Pass 1. Follow the [installer retest](docs/ux/installer-retest.md) with two installed viewers and pinned packages. Record one reused persistent broker under native systemd and launchd and one shared ephemeral broker on manager failure. Check process and owned socket after each exit, disable across upgrade, re-enable, rollback and edited unit preservation. The partial Linux trial used a simulated manager.
- [ ] **F03** (Blocker) · **P30-S03** · Pass 1. Capture process counts, sockets and interface packets or bytes during startup, steady state and withdrawal across the policy and lifecycle matrix. Repeat the same checks with consent crossing a changed scope, an opt-out packet, wrong first or final exit behavior and a separately owned unit altered or stopped. Physical-host and release-candidate trials remain in P32.

## Exit gate and controls

| Gate | Passing evidence | Control | Remaining |
| --- | --- | --- | --- |
| Discovery and consent | Linux private namespace changed gateway MAC and verified connection refusal. Installed two-namespace LAN test recorded approved traffic, withdrawal and reapproval. | Approved scope connected over the same path. | Controlled tailnet and full consent matrix |
| Lifecycle | Linux simulated-manager package test and installed manual-broker preservation at signed `8b1b97c` | Earlier `4912be6` stopped a manual broker on disable. An intermediate candidate reported a live broker stopped. The repeated check at `8b1b97c` observed survival and correct status. | Native manager and two-viewer lease controls |
| Wire and process accounting | Independent socket calls were zero on standalone Ops Mon in [viewer acceptance](docs/ux/viewer-acceptance.md). | Opt-out packet and wrong ownership controls pending. | Interface traffic and process counts |

## Additional candidate trials

At signed `296d959`, [two installed viewers](docs/ux/viewer-ownership.md) reused one temporary broker in either order, relinquished it on last exit, preserved an external persistent instance and started none in standalone mode. The [isolated LAN trial](docs/ux/mesh-traffic.md) measured 882 transmitted bytes during 12.01 seconds of idle discovery. The only two packets during withdrawal were IGMPv3 membership reports. The next ten seconds were silent. Injecting one datagram failed the silence check as expected. These results narrow F02 and F03. Native service ownership, physical peers and the full lifecycle matrix remain open.
