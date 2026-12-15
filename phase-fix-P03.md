# Phase Fix Ledger — P03

- **Phase** P03 · Rust meshd and opt-in discovery
- **Pass** 1
- **Reviewed UTC** 2026-12-15T15:58:03Z
- **Reviewed revision** `91e05c307c727d7fef35cdcf5655b1f27be41f12` on `full-auto/root-20261216`
- **Verdict** NEEDS_FIXES
- **Summary** 1 new open, 0 verified fixed, 0 regressed findings

## Slice audit

| Slice | Issue | GitHub | Verdict | Independent evidence |
| --- | --- | --- | --- | --- |
| P03-S01 | [#33](https://github.com/ndx-au/ndu/issues/33) | Closed | Pass | IPC ownership, competition, stale endpoint recovery and bounded rejection passed. |
| P03-S02 | [#34](https://github.com/ndx-au/ndu/issues/34#issuecomment-7740996021) | Reopened | Fail | Two Unix viewers share samples without backlog. A healthy TCP viewer loses its stream when the local viewer leaves. |
| P03-S03 | [#35](https://github.com/ndx-au/ndu/issues/35) | Closed | Pass | Explicit and passive commands, stub manager denial and retry, no lifecycle provider calls and persistent survival passed. |
| P03-S04 | [#36](https://github.com/ndx-au/ndu/issues/36#issuecomment-7740997733) | Reopened | Fail | Scoped read-only publisher and registry checks passed. The mixed-viewer path stops its established TCP stream early. |
| P03-S05 | [#38](https://github.com/ndx-au/ndu/issues/38) | Closed | Pass | Real LAN discovery and goodbye plus secondary interface withdrawal passed in the private namespace. |
| P03-S06 | [#39](https://github.com/ndx-au/ndu/issues/39) | Closed | Pass | Private directory adapter and published-only, bounded tailnet behavior passed. |
| P03-S07 | [#40](https://github.com/ndx-au/ndu/issues/40) | Closed | Pass | Publisher-only counters and challenge reproduced. Discovery traffic remains separate. |
| P03-S08 | [#41](https://github.com/ndx-au/ndu/issues/41) | Open | Held | Independent mixed-viewer gate failed. |

## Open findings

- [ ] **F01** (Major) · **Slices** [P03-S02](https://github.com/ndx-au/ndu/issues/34#issuecomment-7740996021) and [P03-S04](https://github.com/ndx-au/ndu/issues/36#issuecomment-7740997733) · **Ref** `src/bin/meshd/local.rs:617`
  - First seen and last checked on pass 1 at `91e05c307c727d7fef35cdcf5655b1f27be41f12`.
  - Sampling considers local and network activity. The ephemeral shutdown timer considers local subscribers alone. Closing the local viewer can stop established TCP readers that remain healthy.
  - In a fresh `unshare -Urn` namespace with loopback up and a private runtime, start `meshd run --listen lo=127.0.0.1:0 --fixture-dir <private-fixtures> --fixture-interval-ms 30`. Connect to the reported TCP listener and establish a normal local Unix subscription. Confirm both receive a valid snapshot. Close only the Unix viewer and keep the TCP peer requesting snapshots at about 60 ms cadence for a second. The process exits and removes its endpoint with the TCP peer still reading. Observed unexpected EOF after 9 frames.
  - Preserve healthy TCP progress when local viewers leave. Verify cleanup after the final eligible viewer of either transport disconnects according to the documented ephemeral bound, and keep explicitly persistent operation working. Add a mixed-viewer process test that detects the previous premature exit.

## Exit gates and control log

| Gate | Baseline check | Known-bad control and result |
| --- | --- | --- |
| Ownership, hostile frames and sampling | Rust suite passed 16 ordinary tests across daemon and installer, including IPC ownership, rejection, sample identity, slow-reader progress and local disconnect. | Implementation controls for permissive endpoints, invalid rejection fixtures and accumulating queues are recorded on #33 and #34. Independent mixed-viewer continuation failed on the reviewed revision. |
| Ephemeral cleanup | Abrupt local final viewer exit passed. | Suppressing the shutdown branch in a scratch copy caused the same test to exit 101 at the retained-worker bound. |
| Explicit service lifecycle | Manager rejection, retry, stop and passive provider checks passed. | Reporting a nonzero stub manager status as success caused the same test to exit 101 at the failure-status assertion. |
| Overlap, expiry and scoped discovery | Route overlap, conflict, expiry, TCP scope and both isolated namespace tests passed. | Retaining expired advertisements caused the registry test to exit 101 because the route was still selected at its exact expiry boundary. |
| Counters and interface-loss workload | Measured 0, 6,702 and 27,135 aggregate steady loopback receive bytes with 0, 1 and 4 healthy readers at 100 ms cadence over about 2 s. Four readers each delivered 20 snapshots while a fifth reset and a second listener was withdrawn. An added 1,024-byte application payload registered 1,474 loopback bytes. | Feeding the unchanged counter into the same check exited 1 and reported that the counter missed injected application traffic. |

The exact revision passed 24 installer tests, 40 Python protocol tests and 142 protocol checksums, shell syntax, ShellCheck and daemon-scoped rustfmt. No host service, provider or live discovery network participated.
