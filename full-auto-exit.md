# Full-auto exit report

## M7 · PARTIAL_WITH_BLOCKERS

The candidate is on `candidate/ndu-m7`. The public installer still selects alpha.6. The installer retest used signed `3b3b706`. M7 adds automatic scoped mesh participation, a standalone override, live provider summaries, a diagnostic single-host view, automatic fleet transitions and revised operator diagnostics.

### Latest qualification

See the [mesh qualification register](docs/ux/mesh-qualification.md) for physical blockers and the [pressure retest](docs/ux/pressure-retest.md) for the negotiated extension that supersedes the original pressure finding. The WSL 2 standalone trial passed. No firewall changes or release promotion occurred.

### Verified operator outcomes

All ten regular workflows and the [native package matrix](https://github.com/ndx-au/ndu/actions/runs/49823619461) passed on `3b3b706`. [Ops Man terminal CI](https://github.com/ndx-au/ndu/actions/runs/49823622410) required a retry after a macOS shutdown failure during incomplete input. The [same exit code recurred in mesh mode](https://github.com/ndx-au/ndu/actions/runs/49826188718). A subsequent fix distinguishes explicit writer cancellation from genuine output failures and handles interrupted input during shutdown. The original logs did not capture the exact error. Check the candidate head for subsequent CI results.

- [P28](phase-fix-P28.md) independently reproduced the released installer baseline and challenged the automatic sharing policy. The released baseline remains available for regression comparison.
- [Ops Mon](docs/ux/ops-mon-retest.md) identified the CPU workload and showed device and interface activity. The [fleet and Herdr workload](docs/ux/monitor-performance.md) passed. The [independent viewer checks](docs/ux/viewer-acceptance.md) covered missing observations, partial incidents, narrow layouts, history and local-only isolation.
- [Installer verification](docs/ux/installer-retest.md) exercised user service ownership, quiet mode, standalone, and LAN decisions with simulated service managers. [Sleepi parity](docs/ux/sleepi-parity.md) covered live and offline states. [Consent withdrawal](docs/ux/provider-consent.md) stopped remote delivery while local observation continued.
- [P29](phase-fix-P29.md) verified remote CPU and memory and the Sleepi handoff. The [installed provider harness](docs/ux/provider-controls.md) exposed and verified fixes for retained sampler children and stale frames after viewer suspension. Linux namespaces, test signing and simulated tailnet membership do not establish physical fleet compatibility.
- [P30](phase-fix-P30.md) records scoped LAN tests and remaining native and tailnet checks. [P31](phase-fix-P31.md) covers installer handoff and diagnostics. The [targeted retest](docs/ux/handoff-retest.md) passed both installation routes for printed guidance and confirmed that refusing LAN sharing leaves the port unreachable.
- The [Resource Cop handoff](docs/ux/rcop-handoff.md) recovered after restarts. Elevated and missing pressure both removed the remote summary. A viewer cannot distinguish those states. Local incident history remained readable.

### Follow-up package trials

[Viewer ownership](docs/ux/viewer-ownership.md) passed both launch orders. The [LAN trial](docs/ux/mesh-traffic.md) observed only multicast membership reports during withdrawal. The [installer trial](docs/ux/package-routes.md) found a premature release switch when a managed unit had local edits. Signed `0cbebef` fixed this. Independent Linux package verification and the workspace regression passed. The [native package workflow](https://github.com/ndx-au/ndu/actions/runs/49831353160) builds this revision. Native user sessions and online upgrades remain unqualified.

[Physical LAN trial](docs/ux/physical-lan.md) confirmed one-way live Linux fleet monitoring, loss and recovery. Reverse delivery and automatic macOS LAN identification failed.

### Resume

Complete the [Resource Cop export gate](https://github.com/ndx-au/ndu/issues/155), then recheck #171 and #173. Preserve the Ops Man #98 and #99 action provenance requirements. Complete the component platform gates, managed Linux and macOS user sessions, separate real LAN and tailnet runs, WSL and physical Moshi evidence. Keep the candidate unpublished until P32 passes. No website deployment or live infrastructure changes were made during this run.

## Earlier releases

## M6 · PARTIAL_WITH_BLOCKERS

P18–P26 passed for [v0.1.0-alpha.5](https://github.com/ndx-au/ndu/releases/tag/v0.1.0-alpha.5) at signed source `8ec057f`. P27 remains partial. The [artifact workflow](https://github.com/ndx-au/ndu/actions/runs/49776375097) built 36 executables on four targets. All eleven source workflows passed. Resource Cop's tray handoff test encountered a temporary executable-busy error and passed on rerun. The SSH fixture budget was raised to 15 seconds while retaining its deliberate 30-second timeout control.

We verified the archive digest, signed the native release manifest with Ed25519, compared all 45 draft assets byte-for-byte and verified the public assets anonymously. The public catalogue in `c837289` requires glibc 2.39 for both Linux architectures. The wiki revision is `e486c53`.

Clean Linux x86-64 homes exercised the exact raw GitHub curl command without gh, Python or Cargo, plus JSON diagnostics, fleet sampling, skills and quiet refresh. Independent loopback migration used actual alpha.4 binaries and signed alpha.5 assets. Unsigned metadata and missing Sleepi aborted before activation. An unchanged update fetched only catalogue and manifest. Offline rollback refused modified files, then succeeded with restored binaries. Cancellation and confirmed uninstall preserved Sleepi state.

[Website PR 22](https://github.com/ndx-au/ndx.au_website/pull/22) passed validation and awaits independent review. The production deploy job is intentionally skipped on PRs. Verify the serving endpoint after deployment. [P27 field work](https://github.com/ndx-au/ndu/issues/148) includes live macOS and WSL, user service managers and a constrained remote connection. Hosted cross-builds and simulated SSH do not qualify these trials.

## Historical consolidation report

This report covers the independently verified native workspace integration. The [earlier candidate in PR #84](https://github.com/ndx-au/ndu/pull/84) is in the parent history, along with prior work from PRs #43 and #80.

- Repository and branch — `ndx-au/ndu`, `integrate/native-suite`
- Started UTC — 2026-12-15T15:17:42Z (earliest composition commit in the integration stack)
- Earlier autonomous run finished UTC — 2026-12-15T23:48:39Z
- Consolidation verification completed UTC — 2026-12-16T04:13:59Z
- Consolidation source revision tested — `2a8145b505d96a25fcb5ed1f042e8f032a5b1517`. The subsequent report and state update change documentation only.
- Start revision — `4cd3741`
- P11 independently reviewed revision — `fe5c906`
- Outcome — `PARTIAL_WITH_BLOCKERS`
- Phases — 10 clean, 3 partial, 0 blocked, 0 unplanned
- Workslices — 62 of 72 closed

## Phase outcome matrix

| Phase | Milestone | Status | Workslices closed | Evidence or open gates |
| --- | --- | --- | ---: | --- |
| P00 | M0 | PHASE_CLEAN | 9/9 | Verified integrated evidence in roadmap state |
| P01 | M0 | PHASE_CLEAN | 5/5 | Verified integrated evidence in roadmap state |
| P02 | M0 | PHASE_CLEAN | 8/8 | Verified integrated evidence in roadmap state |
| P03 | M0 | PHASE_CLEAN | 8/8 | [Independent daemon review #41](https://github.com/ndx-au/ndu/issues/41) |
| P04 | M0 | PARTIAL | 4/7 | Approved native fleet and persistence #50–52 |
| P05 | M0 | PHASE_CLEAN | 4/4 | Verified integrated evidence in roadmap state |
| P06 | M0 | PARTIAL | 4/8 | Candidate and public release approvals #60–63 |
| P07 | M1 | PHASE_CLEAN | 5/5 | Verified integrated evidence in roadmap state |
| P08 | M1 | PARTIAL | 3/6 | Native LAN and tailnet #67–69. [Packaged impairment #66](https://github.com/ndx-au/ndu/issues/66) passed |
| P09 | M2 | PHASE_CLEAN | 3/3 | [Independent build client review #77](https://github.com/ndx-au/ndu/issues/77) |
| P10 | M2 | PHASE_CLEAN | 2/2 | [Independent workspace rehearsal #79](https://github.com/ndx-au/ndu/issues/79) |
| P11 | M3 | PHASE_CLEAN | 3/3 | [Independent live ingress review #83](https://github.com/ndx-au/ndu/issues/83#issuecomment-7753747552) |
| P12 | M4 | PHASE_CLEAN | 4/4 | [Signed import #85](https://github.com/ndx-au/ndu/issues/85), [packaging #86](https://github.com/ndx-au/ndu/issues/86), [hosted CI #87](https://github.com/ndx-au/ndu/issues/87) and [independent verification #88](https://github.com/ndx-au/ndu/issues/88) passed. |

## Post-review test maintenance

Revision `ced5f4c` fixed the inherited parallel IPC fixture race observed in
the independent P11 review. The oversized request test now reads and checks
the daemon's explicit limit response before sending any delimiter. Ordinary
requests submit one complete NDJSON frame. The daemon code and its acceptance
assertions are unchanged.

Strict all-targets Clippy, the full Rust suite with parallel test execution and
five additional eight-thread IPC runs passed on Linux. The two native
network-namespace IPC tests retain their existing opt-in instructions.

## Native workspace verification

The signed import preserves the four product prefixes and original issue URLs. New work uses the corresponding NDU roadmap map. The shared manifest resolves 13 first-party MIT packages and 11 unique binary targets on Rust 1.97.1. The build worker stays in the separate NDU Build repository. [Source verification](https://github.com/ndx-au/ndu/issues/85#issuecomment-7758266533)

All nine hosted workflows passed at the tested revision. The locked Linux workspace run recorded 322 passing tests and three existing opt-in meshd cases left out of the default run. Resource Cop’s strict Linux, macOS and Windows checks, desktop fixture smoke tests and Linux packages passed. Linux and macOS dashboard PTY tests and the other product contract checks passed. [Workspace test](https://github.com/ndx-au/ndu/actions/runs/49713775240) · [Native CI evidence](https://github.com/ndx-au/ndu/issues/87#issuecomment-7758949740)

All 21 native artifact and assembly jobs passed. Independent review downloaded the 20 component archives and reconstructed the complete 44-file bundle byte for byte. The bundle includes 36 binaries for Linux and macOS on both Intel and ARM, plus the bootstrap, fallback installer, license and attribution files, marker and checksum manifest. All 43 payload and marker checksums passed. [Artifact run](https://github.com/ndx-au/ndu/actions/runs/49713775297) · [Independent packaging evidence](https://github.com/ndx-au/ndu/issues/86#issuecomment-7758887290)

In disposable Linux x86-64 homes with fixture release metadata, the candidate bootstrap installed the actual hosted bytes on a clean system and over the actual published alpha.4 suite. Offline rollback restored all old binary hashes and links and preserved the Sleepi state marker. Removing a native artifact prevented assembly or activation, as applicable. Tests used no services. The suite bundle remains a hosted artifact for a separate release decision.

## Outstanding qualification

- P04 #50–52 require approved LAN and tailnet sessions with pinned native packages, systemd and launchd lifecycle and uninstall evidence, then independent review. The two local live dashboards and packaged fixture trials provide separate evidence.
- P08 #67–69 require matched native Linux and macOS experiments on operator-approved LAN and tailnet interfaces. Measure actual transport separately from SSH and local Unix socket bytes.
- P06 #60–63 require owner-approved staging, sibling beta qualification, public-source install and rollback, and explicit publication and visibility decisions. Maintain alpha access.
- Replay the approved field handoff under Resource Cop #95 and the Ops Man native fleet issues after host and artifact approval. The isolated three-product test already passed.
- P12 source, hosted artifact, installed lifecycle and independent review checks passed. The first consolidated release remains separate from the candidate verification. Existing physical platform and live rollout requirements retain their original issues. The remote build CLI passed an isolated worker test. Live worker provisioning requires a separate approved deployment and qualification.

## Retained fix ledgers

No `phase-fix-Pxx.md` ledger remains in this candidate. P11 cleared independent pass 1 without a fix pass.

## Resume order

1. Use the verified workspace and its product maps for future edits. Keep historical issue evidence and releases in their original repositories.
2. Arrange approved artifacts, hosts and interfaces. Collect P04 and P08 evidence in the same native fleet trial where possible.
3. Verify all release gates and obtain the publication decisions. Repeat deployment-specific checks when approved.
