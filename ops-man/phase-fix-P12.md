# Phase Fix Ledger — P12

> **Current status.** P14 independently verified two live local Linux viewers sharing one sampler. The earlier upstream-unmapped observation below is historical. Native Linux and macOS dual-viewer trials on approved interfaces under real impairment and independent review remain open in #74 and #75.

- **Phase:** `P12` — Connection health on the factory floor
- **Pass:** 1
- **Reviewed UTC:** 2026-12-15T09:15:12Z
- **Reviewed revision:** `f8e6a384acb4d731fd6619a600c45ac5762b97ac` (`main`)
- **Verdict:** `FIXTURES_CLEAN` (phase remains `NEEDS_FIXES` / blocked on external prerequisite `P12-S04`)
- **Summary:** 1 open (external blocker) · 0 verified fixed · 0 regressed

## Slice audit

| Slice | Issue | GitHub state | Tested rev | Status | Notes |
| --- | --- | --- | --- | --- | --- |
| `P12-S01` | `#71` | CLOSED | `f8e6a384acb4d731fd6619a600c45ac5762b97ac` | PASS | Connection health fields (`transport`, `last_valid_age`, `retries`, `rate`, `degraded_reason`) in JSON and compact `80x24`/`120x40` terminal detail; pressure independence verified. |
| `P12-S02` | `#72` | CLOSED | `f8e6a384acb4d731fd6619a600c45ac5762b97ac` | PASS | Disconnect navigation responsiveness (`< 3.0s`), monotonic expiry (`null` provider metrics, preserved connection health), zero remote controls, and replay isolation verified. |
| `P12-S03` | `#73` | CLOSED | `f8e6a384acb4d731fd6619a600c45ac5762b97ac` | PASS | `scripts/check_p12.py` and all four known-bad controls independently reproduced and observed to fail as expected. |
| `P12-S04` | `#74` | OPEN | — | BLOCKED | External blockers: `ndx-au/ndu` P02 (`#11`–`#14` open), `ndx-au/ndu` P03 (live `meshd` streams unmapped), and macOS hardware unavailable. |
| `P12-S05` | `#75` | OPEN | `f8e6a384acb4d731fd6619a600c45ac5762b97ac` | OPEN | Pass 1 independent verification complete for `P12-S01`–`P12-S03`; remains open pending `P12-S04` live Linux/macOS qualification (`#60`/`#61`, `#65`/`#66` retained). |

## Open findings

- [ ] **F01** (`Blocker`) — **Slice:** `P12-S04` (`#74`) / `P12-S05` (`#75`) · **Ref:** `ROADMAP.md#P12`
  - **First seen:** Pass 1 (`f8e6a384acb4d731fd6619a600c45ac5762b97ac`) · **Last checked:** Pass 1 (`f8e6a384acb4d731fd6619a600c45ac5762b97ac`)
  - **Defect:** Live cross-platform dual-viewer and single-sampler-per-host qualification against real `ndx-au/ndu` `meshd` streams on Linux and macOS cannot execute yet due to external prerequisites. Simulated `mesh-p12` / `mesh-outage` fixtures and local-socket tests (`P12-S01`–`P12-S03`) are clean but cannot substitute for `P12-S04` live qualification.
  - **Reproduce:** Inspect `ndx-au/ndu` P02 (`#11`–`#14` open), `ndx-au/ndu` P03 (unmapped), and `#74` handover comment.
  - **Expected vs observed:** Expected live Linux and macOS dual-viewer runs with 1 sampler per host against live `meshd`; observed `P12-S04` blocked on upstream `ndx-au/ndu` P02/P03 and macOS hardware availability.
  - **Required to close:** Complete `ndx-au/ndu` P02 (`#11`–`#14`) and P03, execute `P12-S04` (`#74`) on Linux and macOS with live `meshd` and dual viewers (1 sampler per host), cross-reference `#60`/`#61`, retain `#65`/`#66` for release review, and re-run `$ndx-verify-phase P12`.

## Exit gate & known-bad control log (Pass 1)

| Gate | Passing check | Known-bad control | Expected vs observed failure | Result |
| --- | --- | --- | --- | --- |
| Clean-room build, lint & unit/integration tests | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (24 passed), `cargo build --locked --release` | N/A | N/A | PASS |
| CLI, terminal parity, actions & regression suites | `check_cli.py`, `check_console.py`, `check_actions.py`, `check_p08.py`, `check_p09.py`, `check_p10.py` all exit 0 | Embedded suite known-bad controls (`wake on refresh`, `identity swap`, `incorrect unit`, `missing as zero`, `blocking on hung provider`, `mesh listener on default`, `mesh selection routing to local action`, etc.) | All rejected with `AssertionError` as expected | PASS |
| `P12-S01` / `P12-S03` pressure vs link health independence | `scripts/check_p12.py` (`mesh-p12` healthy/high-pressure and failing/normal-pressure) | Conflate high pressure as `degraded_reason="high_pressure"` or mask failing link `degraded_reason=None` | Expected `AssertionError`; observed `REJECTED (known-bad control)` for both | PASS |
| `P12-S02` / `P12-S03` expiry & replay isolation | `scripts/check_p12.py` (`mesh-outage` + `mesh-p12` expired peer) & `cargo test` `connection_health_pressure_independence_expiry_and_replay_isolation` | Stale replay recovery marking expired peer `fresh` / `available` | Expected `AssertionError`; observed `REJECTED (known-bad control): stale replay recovery marking expired peer healthy` | PASS |
| `P12-S02` / `P12-S03` read-only remote control isolation | `ops-man wake/cancel --mesh --controls --confirm` exit 2 + PTY `w`/`c` zero writes | Remote control write leakage on mesh target | Expected `AssertionError`; observed `REJECTED (known-bad control): remote control leakage on mesh target` | PASS |
| `P12-S02` / `P12-S03` disconnect navigation responsiveness | Live Unix socket drop + `]`, `3`, `1` navigation `< 3.0s` | Blocked keyboard navigation during disconnect | Expected `AssertionError`; observed `REJECTED (known-bad control): blocked keyboard navigation during disconnect` | PASS |
| `P12-S04` cross-platform dual viewers & live `meshd` | Pending external prerequisites | Fixture pass cannot substitute for live `meshd` | Blocked on `ndx-au/ndu` P02 (`#11`–`#14`), P03, and macOS hardware | BLOCKED (`F01`) |
