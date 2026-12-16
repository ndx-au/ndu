# Full-auto exit report

This checkpoint covers the native workspace integration branch. The [earlier candidate in PR #84](https://github.com/ndx-au/ndu/pull/84) is already in the parent history, along with prior work from PRs #43 and #80. P12 acceptance is underway.

- Repository and branch — `ndx-au/ndu`, `integrate/native-suite`
- Started UTC — 2026-12-15T15:17:42Z (earliest composition commit in the integration stack)
- Earlier autonomous run finished UTC — 2026-12-15T23:48:39Z
- Consolidation checkpoint reviewed revision — `2c30e13`
- Start revision — `4cd3741`
- P11 independently reviewed revision — `fe5c906`
- Outcome — `PARTIAL_WITH_BLOCKERS`
- Phases — 9 clean, 4 partial, 0 blocked, 0 unplanned
- Workslices — 59 of 72 closed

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
| P12 | M4 | PARTIAL | 1/4 | [Signed source and locked workspace #85](https://github.com/ndx-au/ndu/issues/85#issuecomment-7758266533) verified. Packaging, hosted matrix and independent review remain open on #86–88. |

## Post-review test maintenance

Revision `ced5f4c` fixed the inherited parallel IPC fixture race observed in
the independent P11 review. The oversized request test now reads and checks
the daemon's explicit limit response before sending any delimiter. Ordinary
requests submit one complete NDJSON frame. The daemon code and its acceptance
assertions are unchanged.

Strict all-targets Clippy, the full Rust suite with parallel test execution and
five additional eight-thread IPC runs passed on Linux. The two native
network-namespace IPC tests retain their existing opt-in instructions.

## Consolidation checkpoint

The signed import preserves product prefixes and original issue URLs. New product work uses the scoped NDU map. The workflow port adds one bounded Linux run of `cargo test --workspace --locked` and native product checks for Linux, macOS and the existing Windows Resource Cop targets. CI can assemble the component outputs from a single revision without publishing a release. Early hosted checks found edition-specific changes needed by Resource Cop and invalid multiline package version metadata. The integration branch contains corrections and is awaiting the exact candidate results. The isolated venue and remaining live qualification follow their existing gates.

## Outstanding qualification

- P04 #50–52 require approved LAN and tailnet sessions with pinned native packages, systemd and launchd lifecycle and uninstall evidence, then independent review. The two local live dashboards and packaged fixture trials provide separate evidence.
- P08 #67–69 require matched native Linux and macOS experiments on operator-approved LAN and tailnet interfaces. Measure actual transport separately from SSH and local Unix socket bytes.
- P06 #60–63 require owner-approved staging, sibling beta qualification, public-source install and rollback, and explicit publication and visibility decisions. Maintain alpha access.
- Replay the approved field handoff under Resource Cop #95 and the Ops Man native fleet issues after host and artifact approval. The isolated three-product test already passed.
- P12 #86–88 require the hosted artifact checks, clean install, upgrade and rollback from the published suite, and independent integrated review. The four imported source pins already have MIT first-party metadata, including Resource Cop’s signed conversion. Sleepi ships the native runtime in alpha.4. Existing platform and live rollout requirements remain with their original issues. The remote build CLI passed an isolated worker test. Live worker provisioning requires a separate approved deployment and qualification.

## Retained fix ledgers

No `phase-fix-Pxx.md` ledger remains in this candidate. P11 cleared independent pass 1 without a fix pass.

## Resume order

1. Complete the exact P12 CI, packaging and independent review. Verify issue origin links before handing off canonical development.
2. Arrange approved artifacts, hosts and interfaces. Collect P04 and P08 evidence in the same native fleet trial where possible.
3. Verify all release gates and obtain the publication decisions. Repeat deployment-specific checks when approved.
