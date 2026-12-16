# Full-Auto Exit Report

## Suite M7 · Partial qualification

Provider diagnostics, labeled replay and terminal layout trials passed. The [viewer retest](../docs/ux/viewer-acceptance.md) records partial acceptance for P16 and P17. Live controls remain separate from read-only mesh. The exact comparison binaries for [#98](https://github.com/ndx-au/ndu/issues/98) were unavailable in the inspected local and hosted artifacts. Source pins and a frozen Python wheel do not establish the same executable comparison. Recover the exact pins and repeat the same state assertions on the bound and omitted-binding cases before #99 and #165 can close.

## Previous run

- **Repository:** `ndx-au/ops-man` (`qualify/pinned-r7-ssh`, draft PR #79)
- **Run window UTC:** 2026-12-15T09:17:39Z to 2026-12-16T00:08:35Z
- **Start revision:** `cbad022` · **Integrated revision before this report:** `ba218f6`
- **Overall outcome:** `PARTIAL_WITH_BLOCKERS`
- **Phases:** 12 clean · 4 partial · 0 blocked · 0 unplanned. 74 of 82 workslices closed.

The draft integrates both signed review lines. Provider and package evidence was
collected at its recorded executable revisions. The integrated branch is the
candidate for any subsequent field qualification.

## Phase outcome matrix

| Phase | Milestone | Status | Fix passes used | Slices closed / total | Retained fix ledger | Notes |
| --- | --- | --- | ---: | ---: | --- | --- |
| `P00` | `M0` | `PHASE_CLEAN` | 0 | 5 / 5 | — | [CLI, schema, deterministic fixtures](https://github.com/ndx-au/ops-man/issues/6) |
| `P01` | `M0` | `PHASE_CLEAN` | 1 | 6 / 6 | — | [Cleared with pinned Resource Cop P13 (`M005.003`)](https://github.com/ndx-au/ops-man/issues/16) |
| `P02` | `M0` | `PHASE_CLEAN` | 0 | 4 / 4 | — | [Real PTY journeys](https://github.com/ndx-au/ops-man/issues/10) · [Stitch design](.stitch/DESIGN.md) |
| `P03` | `M0` | `PHASE_CLEAN` | 2 | 8 / 8 | — | Installed read-only parity and isolated SSH independently verified in [#24](https://github.com/ndx-au/ops-man/issues/24#issuecomment-7753526035). |
| `P04` | `M1` | `PHASE_CLEAN` | 1 | 6 / 6 | — | Disposable wake, structured cancel, and passive control checks independently verified in [#30](https://github.com/ndx-au/ops-man/issues/30#issuecomment-7753527216). |
| `P05` | `M2` | `PHASE_CLEAN` | 2 | 5 / 5 | — | [Redacted export, offline replay, conflicting IDs](https://github.com/ndx-au/ops-man/issues/35) |
| `P06` | `M2` | `PHASE_CLEAN` | 1 | 6 / 6 | — | Packaged 600-second fixture and pinned-provider checks independently verified in [#41](https://github.com/ndx-au/ops-man/issues/41#issuecomment-7753528465). |
| `P07` | `M3` | `PHASE_CLEAN` | 1 | 5 / 5 | — | [Two isolated SSH targets](https://github.com/ndx-au/ops-man/issues/46) |
| `P08` | `M4` | `PHASE_CLEAN` | 0 | 8 / 8 | — | [Cleared with pinned P13 binaries (`M005.003`); state alert fixed in `b4ea470`](https://github.com/ndx-au/ops-man/issues/55) |
| `P09` | `M4` | `PARTIAL` | 0 | 4 / 6 | [`phase-fix-P09.md`](phase-fix-P09.md) | Live local subscription verified by P14. Approved LAN or tailnet trial and independent review remain open. B01. |
| `P10` | `M4` | `PARTIAL` | 0 | 3 / 5 | [`phase-fix-P10.md`](phase-fix-P10.md) | Real fleet inspection and public-beta approval remain open. B03. |
| `P11` | `M5` | `PHASE_CLEAN` | 0 | 4 / 4 | — | [Pinned Resource Cop P13 & Sleepi P13 matrix (`M005.003`)](https://github.com/ndx-au/ops-man/issues/70) |
| `P12` | `M5` | `PARTIAL` | 0 | 3 / 5 | [`phase-fix-P12.md`](phase-fix-P12.md) | Fixture checks passed. Native Linux and macOS dual-viewer degraded-link trial remains open. B02. |
| `P13` | `M6` | `PHASE_CLEAN` | 1 | 3 / 3 | — | Terminal loss, shutdown under stalled output, and cleanup independently verified in [#78](https://github.com/ndx-au/ops-man/issues/78#issuecomment-7752583671). |
| `P14` | `M7` | `PHASE_CLEAN` | 0 | 3 / 3 | — | Dual installed viewers and pinned live Resource Cop telemetry independently verified in [#82](https://github.com/ndx-au/ops-man/issues/82#issuecomment-7753432258). |
| `P15` | `M8` | `PARTIAL` | 0 | 1 / 3 | [F01](phase-fix-P15.md) | Native adapter fixtures and ordinary packaged CLI and PTY actions passed. Exact packaged replacement checks passed. Final same-check control evidence and independent phase clearance remain open. B04. |

## Verified scope

- The pinned SSH evaluation used one Linux kernel and private loopback. In the
  independent 600-second replay, the console used 0.253% of one core, 4,688 KiB
  peak RSS and 17.83 ms p95 key latency. The separate full fixture hit 1.195%
  console CPU at 100 services, 100 workloads and 1,000 events. Both rejected
  the blocked-render control. [Independent benchmark replay](docs/pinned-r7-evidence.md#independent-replay)
- Independent P13 review confirmed bounded exit even while the terminal blocked
  writes. The two earlier stopped-output variants exceeded the two-second
  deadline. [P13 evidence](https://github.com/ndx-au/ops-man/issues/78#issuecomment-7752583671)
- P14 verified the real observer handshake and two installed viewers on local
  Linux Unix sockets. The viewers received the same Resource Cop sample, the
  remaining viewer outlived its peer, descriptors returned to baseline and a
  viewer reconnected after daemon restart. [Live mesh evidence](docs/live-mesh-evidence.md)

## Unresolved blockers and deferred work

- **B01 · Approved network qualification.** [#60](https://github.com/ndx-au/ops-man/issues/60)
  and [#61](https://github.com/ndx-au/ops-man/issues/61) require a pinned
  meshd LAN or tailnet trial. P14 establishes local compatibility. Run the
  installed CLI and TUI on approved interfaces and record shared sampling,
  disconnect and crash teardown, interface exposure and separate R7 costs.
  Then run independent P09 verification.
- **B02 · Native fleet qualification.** After P09, run the dual-viewer
  Linux and macOS constrained-link matrix in [#74](https://github.com/ndx-au/ops-man/issues/74),
  then independent review in [#75](https://github.com/ndx-au/ops-man/issues/75).
  The isolated Linux IPC trial leaves native dual-viewer link degradation,
  expiry and recovery open.
- **B03 · Release decision.** [#65](https://github.com/ndx-au/ops-man/issues/65)
  and [#66](https://github.com/ndx-au/ops-man/issues/66) require real fleet
  inspection, repeated pinned load tests, and explicit human approval of
  public history, licensing, security and repository visibility. Both ten-minute
  windows cover the reviewed Linux package scope.
- **B04 · Final native action qualification.** The Ops Man adapter passed
  native and legacy CLI and interactive fixture checks at signed `ba218f6`.
  A retained disposable Linux run with the `f857bdf` debug executable recorded
  successful installed CLI wake and cancel in both runtimes, explicit
  refusal when a native target changed, and unchanged replacement state.
  The omitted-binding controls reached the provider and changed replacement
  state. The retained result predates the final harness assertion updates.
  The ordinary packaged CLI and interactive confirmation were subsequently
  verified with both exact installed providers, including no dispatch on decline.
  The signed `2386311` release package also passed both positive replacement checks
  using the final harness. Each command dispatched once, and the native provider
  explicitly refused the stale target without changing the replacement. Independent
  pass 1 reproduced ordinary CLI and PTY checks from that release. F01 records
  the missing traceable control evidence under the same final checks on #84.
  The issue permits either an old-dispatch comparator or a controlled mutation.
  Independent reproduction and phase clearance remain on #85.
  [Packaged lifecycle evidence](https://github.com/ndx-au/ops-man/issues/84#issuecomment-7754519338)
  [Packaged CLI and PTY evidence](https://github.com/ndx-au/ops-man/issues/84#issuecomment-7754318998)
  [Adapter evidence](https://github.com/ndx-au/ops-man/issues/83#issuecomment-7754153834)
  · [Installed trial handover](https://github.com/ndx-au/ops-man/issues/84#issuecomment-7754155016)
- **Deferred provider rotation.** The pinned Python client used 10.89% of
  one core during the separate ten-minute SSH replay. Sleepi P24 owns
  installed status compatibility, native cost comparisons and its release
  gates. Legacy Python actions retain the gap between the final snapshot
  and provider execution.
  [Sleepi P24](https://github.com/ndx-au/sleepi/issues/129)

## Retained fix ledgers

- [P09](phase-fix-P09.md), approved network qualification
- [P10](phase-fix-P10.md), fleet and human release decision
- [P12](phase-fix-P12.md), native cross-platform link qualification

## Resume order

1. Resolve the remaining packaged control evidence on #84,
   then independently review P15 on #85. Continue field preparation in parallel.
2. Run the approved P09 network trial and independent review, then run
   P12 on native Linux and macOS.
3. Complete the fleet and human public-beta decision in P10 and reconcile the
   roadmap after each transition.
