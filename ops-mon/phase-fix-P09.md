# Phase Fix Ledger — P09

- **Phase:** `P09` — macOS sampling and mixed fleet display
- **Pass:** 2
- **Reviewed UTC:** 2026-12-15T09:09:31Z
- **Reviewed revision:** `410d184ac9f4f7daa07fdf979c9cec77b7c49598` (`main`, code at `c236838d7c5517d002f9d5cb3155e7b5386c59f7`)
- **Pass 1 verdict:** `NEEDS_FIXES` (`PARTIAL_WITH_BLOCKERS` — 0 actionable local defects, 1 external blocker at that revision)
- **Pass 2 reviewed UTC:** 2026-12-16T01:17:39Z
- **Pass 2 reviewed revision:** `cc98d1e7e47f3726b35c63708f23f6841fb45729`
- **Pass 2 verdict:** `NEEDS_FIXES` (`PARTIAL_WITH_BLOCKERS`, one external finding)
- **Current summary:** F02 verified fixed. F01 remains open on physical macOS hardware.

## Slice audit

| Slice | Issue | GitHub state | Tested rev | Status | Notes |
| --- | --- | --- | --- | --- | --- |
| `P09-S01` | `#40` | CLOSED (`completed`) | `c236838d7c5517d002f9d5cb3155e7b5386c59f7` | PASS | Warm CPU counters across subscriptions, explicit `warming_up` state without fabricated zero, `from_darwin_counters()`, and explicit unavailable metrics independently verified. |
| `P09-S02` | `#41` | CLOSED (`completed`) | `67a5b68` | PASS (independent pass 2) | Independently measured 0.876% core CPU over 604.756 seconds, 6.93 ms p95 across 1,471 keys, and 4,156 KiB peak RSS. [Evidence](https://github.com/ndx-au/ops-mon/issues/41#issuecomment-7755602270) |
| `P09-S03` | `#42` | OPEN | — | BLOCKED (External) | Real macOS hardware unavailable on this Linux host for 100-cold-start trial, live macOS collector/viewer qualification, and `#34` platform evidence attachment. |
| `P09-S04` | `#43` | OPEN | `410d184ac9f4f7daa07fdf979c9cec77b7c49598` | OPEN | Independent local verification passed; remains open until `P09-S03` (`#42`) completes real macOS qualification (preserving `#19`, `#20`, `#33`, `#34`, `#35`). |

## Open findings

### Unresolvable external blockers

- [ ] **F01** (`Blocker`, external hardware) — **Slice:** `P09-S03` (`#42`, gates `P09-S04` `#43`) · **Ref:** `ROADMAP.md` (`P09 · Exit gates`) / `docs/clients.md`
  - **First seen:** Pass `1` (`410d184ac9f4f7daa07fdf979c9cec77b7c49598`) · **Last checked:** Pass `1` (`410d184ac9f4f7daa07fdf979c9cec77b7c49598`)
  - **Defect:** Real macOS 100-cold-start trial and live macOS collector/viewer qualification in grid and slideshow have not been executed because physical macOS hardware is unavailable on this Linux `x86_64` build host, leaving `#42` and `#43` open and `#34` without macOS platform evidence.
  - **Reproduce:** Inspect `gh api repos/ndx-au/ops-mon/issues/42` on this Linux host; no macOS host or Darwin target runner is available.
  - **Expected vs observed:** Expected `100/100` cold starts on a real Mac (`warming_up: true`, `cpu_percent: null` on first insufficient interval, valid CPU delta by second valid interval, `0` fabricated zeros), live macOS collector + viewer grid/slideshow reconnect/resize/pause evidence under packet loss, and sanitized platform evidence attached to `#34`; observed Linux/Darwin-fixture and PTY mixed-fleet verification only.
  - **Required to close:** Run the 100-cold-start trial and live macOS collector/viewer qualification on a real macOS host at `c236838d7c5517d002f9d5cb3155e7b5386c59f7` (or later), attach sanitized evidence to `#34`, close `#42` as `completed` (keeping `#19`, `#20`, `#33`, `#34`, `#35` untouched), and re-run `ndx-verify-phase P09` for `#43`.

## Verified fixed (awaiting full phase clearance)

- [x] **F02** — Independent pass 2 verified 0.876% core CPU over 604.756 seconds, 6.93 ms p95 across 1,471 keys, and 4,156 KiB peak RSS. The sustained fixture passed recovery, resize, child cleanup and no catch-up. Fabricated-zero and 142.50 ms latency controls were rejected. Live mesh, terminal lifecycle, constrained replay and strict Rust checks passed. [Independent review](https://github.com/ndx-au/ops-mon/issues/43#issuecomment-7755602701)

## Exit gate & known-bad control log (Pass 1)

| Gate | Passing check | Known-bad control | Expected vs observed failure | Result |
| --- | --- | --- | --- | --- |
| Build, lint & tests | `cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked` (`44` unit + `15` integration) + `cargo build --release --locked` | — | — | PASS |
| Warm CPU & `warming_up` validation | `warm_cpu_counters_persist_across_subscriptions`, `darwin_machine_sample_marks_warming_up_and_unavailable_without_zeros`, `darwin_counters_warmup_and_reset` | `MachineSample::validate()` with `cpu_percent: Some(0.0)` while `warming_up` and with `0.0` on unavailable fields (`cpu_percent`, `io_pressure_percent`) | Expected `Err("cpu_percent must be absent while warming_up")` and `Err("fabricated zero for unavailable field")`; observed both rejected in unit tests | PASS |
| Mixed fleet under packet loss | `tests/mixed_fleet_loss.py` (`23` key samples, `p95_key_ms: 8.08`, `peak_rss_kib: 3904`, `cpu_core_pct: 0.417`, `max_children: 2`, `lossy_mac_calls: 11`, resizes `120x40`/`40x12`/`32x16`/`20x6`/`80x24`) | `fabricated_zero_control` (`"  cpu           0.00% "`) and `key_budget_control` (`142.5 ms >= 100.0 ms`) | Expected `AssertionError` for both controls; observed both rejected (`fabricated 0.00% detected:`, `p95 key latency 142.50 ms >= 100.00 ms`) | PASS |
| R5 smoke benchmark | `tests/performance.py --smoke` (`12.00s`, `first_ms: 39.97`, `key_p95_ms: 3.76`, `unchanged_bytes: 0`, `cpu_percent: 0.333%`, `peak_kib: 3384`, `rss_drift_kib: 0.0`, `idle_fds: [6, 6]`, `children: [0, 4]`) | — | — | PASS |
| Real macOS 100-cold-start & live qualification | `P09-S03` (`#42`) & `P09-S04` (`#43`) | — | Blocked by unavailable physical macOS hardware on this Linux host | BLOCKED (External) |
