# Full-Auto Exit Report

## Suite M7 · Partial qualification

P12 and P13 passed independent Linux trials. P14's isolated automatic fleet checks passed. Physical two-host acceptance [#178](https://github.com/ndx-au/ndu/issues/178) remains open, so P15 is partial. Standalone and automatic sessions, PID attribution, five-minute history, manual layout retention and stale fallback were exercised. The [performance retest](../docs/ux/monitor-performance.md) records the ten-minute workload and live Herdr split. Detailed macOS process, device and interface views remain unsupported. Physical Moshi remains unqualified.

## Previous run

- **Repository:** `ndx-au/ops-mon` (`main`)
- **Started UTC:** `2026-12-15T08:55:31Z` · **Finished UTC:** `2026-12-15T23:38:31Z`
- **Start revision:** `1d6b7a7ca09b7008b5d80f56b360851659428a38` · **End revision:** `fcd9327bfd5cb85ab82109547bbcb247a2ad4db8` (last reviewed revision before final reconciliation)
- **Overall outcome:** `PARTIAL_WITH_BLOCKERS`
- **Phases:** `9` clean · `3` partial · `0` blocked · `0` unplanned
- **Workslices:** `40` of `47` closed with evidence. See the [roadmap](ROADMAP.md) and [live issue snapshot](ROADMAP.state.json).

A subsequent sustained Linux replay at `df64273` reopened [#41](https://github.com/ndx-au/ops-mon/issues/41#issuecomment-7754881803). The [fix pass 1 replay](https://github.com/ndx-au/ops-mon/issues/41#issuecomment-7755249704) passed at `67a5b68` and closed #41. The independent replay verified F02 fixed at 0.876% core CPU over 604.756 seconds, 6.93 ms p95 across 1,471 keys, and 4,156 KiB peak RSS. [Pass 2 evidence](https://github.com/ndx-au/ops-mon/issues/43#issuecomment-7755602701)

## Phase outcome matrix

| Phase | Milestone | Status | Fix passes used | Slices closed / total | Retained fix ledger | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| `P00` | `M0` | `PHASE_CLEAN` | 1 | 3 / 3 | *(deleted)* | [Launch gate](https://github.com/ndx-au/ops-mon/issues/3) passed after rejecting invisible labels and titles. |
| `P01` | `M0` | `PHASE_CLEAN` | 0 | 3 / 3 | *(deleted)* | [Linux gate](https://github.com/ndx-au/ops-mon/issues/7) covered deltas, exact mounts, freshness and terminal restoration. |
| `P02` | `M1` | `PHASE_CLEAN` | 1 | 4 / 4 | *(deleted)* | [Collection gate](https://github.com/ndx-au/ops-mon/issues/11) passed after bounding local disk probes and correcting fixture startup delays. |
| `P03` | `M1` | `PHASE_CLEAN` | 0 | 4 / 4 | *(deleted)* | [Display gate](https://github.com/ndx-au/ops-mon/issues/15) passed grid, slides, focus, pause, resizing and SSH reconnect. |
| `P04` | `M2` | `PARTIAL` | 0 | 3 / 5 | [phase-fix-P04.md](phase-fix-P04.md) | Install, performance and Herdr passed. Physical Moshi evidence (`#19`) and independent sign-off (`#20`) remain open. |
| `P05` | `M3` | `PHASE_CLEAN` | 0 | 4 / 4 | *(deleted)* | [Sampling loop gate](https://github.com/ndx-au/ops-mon/issues/25) passed bounded multi-subscriber sampling and passive `--sample` JSON output. |
| `P06` | `M3` | `PHASE_CLEAN` | 0 | 4 / 4 | *(deleted)* | [Opt-in mesh gate](https://github.com/ndx-au/ops-mon/issues/29) passed `--mesh` lease lifecycle, fixtures-first peer views, transport policies, and no-SSH-fallback controls (`f6153f7`). |
| `P07` | `M3` | `PARTIAL` | 0 | 3 / 6 | [phase-fix-P07.md](phase-fix-P07.md) | All local slices (`#30`–`#32`) passed independent verification (`113a00c`). Physical Moshi (`#33`), non-Linux packages / human public-beta sign-off (`#34`), and final gate (`#35`) remain open. |
| `P08` | `M4` | `PHASE_CLEAN` | 0 | 4 / 4 | *(deleted)* | [Low-bandwidth collection gate](https://github.com/ndx-au/ops-mon/issues/39) passed declarative constrained profiles, owned SSH reuse, compact samples, and 10-minute link-timeout trials (`82e00f6`). |
| `P09` | `M4` | `PARTIAL` | 1 | 2 / 4 | [phase-fix-P09.md](phase-fix-P09.md) | Independent pass 2 verified the sustained Linux CPU fix. Real macOS qualification #42 and final gate #43 are open. |
| `P10` | `M5` | `PHASE_CLEAN` | 1 | 3 / 3 | *(deleted)* | Terminal disconnect and paused-output cleanup passed independent pass 2. [Evidence](https://github.com/ndx-au/ops-mon/issues/46#issuecomment-7752472725) |
| `P11` | `M6` | `PHASE_CLEAN` | 0 | 3 / 3 | *(none)* | Two real dashboard clients used the pinned observer socket over local IPC. [Independent gate](https://github.com/ndx-au/ops-mon/issues/50) |

## Terminal and live mesh verification

P10 reproduced both the terminal-disconnect spin and the stalled-output shutdown failure. The patched candidate passed the same watchdog, and the earlier binaries failed it.

P11 passed an independent build and a real two-viewer PTY trial with pinned NDU meshd and a controlled Ops Mon publisher. Grid and slideshow shared the sampler, recovered after daemon restart, and released their viewer sockets on exit. The omitted-handshake and retained-subscription controls failed the corresponding assertions. Local Unix IPC evidence leaves physical link and native fleet gates open.

## Earlier P09 execution and independent verification

- **`P09-S01` (`#40`) & `P09-S02` (`#41`) at `c236838` (independently verified in clean-room Pass 1 at `410d184` / `bdad5ab`):**
  - `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (`44` unit + `15` integration tests), and `cargo build --release --locked` passed.
  - Warm CPU counter baselines persist across overlapping and sequential subscriptions without dropping back to `warming_up` when a valid prior baseline exists; cold starts emit `warming_up` with `cpu_percent` absent (`None`), and `MachineSample::validate()` rejects fabricated `0.0` while `warming_up` or on unavailable fields (`io_pressure_percent`, `memory_pressure_percent`, missing mounts, absent network counters).
  - `tests/mixed_fleet_loss.py` (`23` key samples, `p95_key_ms: 8.08`, `peak_rss_kib: 3904`, `cpu_core_pct: 0.417`, `max_children: 2`, `lossy_mac_calls: 11`, resizes `120x40`/`40x12`/`32x16`/`20x6`/`80x24`, pause/unpause, `lossy-mac` reconnect/recovery without catch-up burst) and `tests/performance.py --smoke` (`first_ms: 39.97`, `key_p95_ms: 3.76`, `unchanged_bytes: 0`, `cpu_percent: 0.333%`, `peak_kib: 3384`, `rss_drift_kib: 0.0`, `idle_fds: [6, 6]`, `children: [0, 4]`) passed.
  - Known-bad controls (`MachineSample::validate()` fabricated `0.0` rejections, `fabricated_zero_control`, and `key_budget_control`) failed as expected.

## Unresolvable blockers & deferred items

- **B01** (`External qualification`)
  - **Scope:** `P04` · Slices/Issues: `P04-S04` (`#19`), `P04-S05` (`#20`) (tracked in `phase-fix-P04.md` finding `F01`, plus operator checklist `#21`)
  - **Details:** No physical Moshi phone client is available on this Linux host. Desktop OpenSSH/tmux rehearsal cannot substitute for real Moshi input, orientation, and reconnect evidence.
  - **Work completed around it:** SSH/tmux reconnect rehearsal, R5 release benchmark, installation docs, and Herdr 0.8.2 split-pane qualification completed and verified.
  - **Action required to unblock:** Run the [remaining phone trial](docs/clients.md#remaining-phone-trial) on physical Moshi hardware, attach sanitized evidence to `#19`, close `#19`, and rerun `ndx-verify-phase P04` to close `#20`.

- **B02** (`Environment/Hardware` — `External qualification`)
  - **Scope:** `P07` · Slices/Issues: `P07-S04` (`#33`), `P07-S06` (`#35`) (tracked in `phase-fix-P07.md` finding `F01`)
  - **Details:** Real physical Moshi `32x16` portrait, orientation change, single-character navigation, pause, and persistent-session reconnect trial cannot run without physical Moshi hardware.
  - **Work completed around it:** Simulated `32x16` PTY portrait branding/navigation fallback (`OPS MON`) and `20x6` resize fallback verified cleanly.
  - **Action required to unblock:** Execute the physical Moshi portrait and reconnect trial on real hardware, attach evidence to `#33`, and close `#33`.

- **B03** (`Environment/Hardware` & `Permissions/Credentials` — external platform & human sign-off)
  - **Scope:** `P07` · Slices/Issues: `P07-S05` (`#34`), `P07-S06` (`#35`) (tracked in `phase-fix-P07.md` finding `F02`)
  - **Details:** Non-Linux target runners/hardware (e.g., macOS) are unavailable on this Linux host to verify non-Linux package build/install/update/rollback, and explicit human sign-off is required for public-beta promotion and changing repository visibility (`PRIVATE` preserved).
  - **Work completed around it:** Full Linux `x86_64` standalone `git archive` build, tarball install/update/rollback, licensing/secret/security audit, and doc-vs-binary parity verified in `P07-S03` (`#32`).
  - **Action required to unblock:** Verify non-Linux packages on target runners, grant explicit human sign-off for public-beta promotion and repository visibility on `#34`, close `#34`, and run `ndx-verify-phase P07` to close `#35`.

- **B04** (`Environment/Hardware` — `External qualification`)
  - **Scope:** `P09` · Slices/Issues: `P09-S03` (`#42`), `P09-S04` (`#43`) (tracked in `phase-fix-P09.md` finding `F01`)
  - **Details:** Real macOS hardware is unavailable on this Linux `x86_64` host to run 100 cold starts (`warming_up` on first insufficient interval, valid CPU delta by second valid interval, `0` fabricated zeros) and live macOS collector/viewer qualification in grid and slideshow alongside a Linux peer.
  - **Work completed around it:** Warm CPU counter baseline preservation, explicit `warming_up` state, `darwin::from_darwin_counters()`, `MachineSample::validate()` negative controls, and `tests/mixed_fleet_loss.py` PTY stress testing all implemented and independently verified (`c236838`, `bdad5ab`).
  - **Staged hardware test:** The [strict two-frame harness](https://github.com/ndx-au/ops-mon/pull/47) passed hosted checks. The physical Mac was offline during the recent attempt.
  - **Action required to unblock:** Run the pinned harness and the macOS collector/viewer grid and slideshow trial on a real Mac. Attach sanitized platform evidence to `#34`, close `#42`, and rerun `ndx-verify-phase P09`.

## Retained `phase-fix-Pxx.md` files

- [phase-fix-P04.md](phase-fix-P04.md) — `F01` (physical Moshi trial `#19`, `#20`).
- [phase-fix-P07.md](phase-fix-P07.md) — `F01` (physical Moshi portrait/reconnect `#33`), `F02` (non-Linux packages & human public-beta sign-off `#34`, `#35`).
- [phase-fix-P09.md](phase-fix-P09.md) — `F01` (real macOS hardware qualification) with `F02` verified fixed.

## Recommended resume order

1. On a real Mac, run the 100-cold-start and live macOS collector/viewer qualification (`P09-S03` `#42`), attach sanitized platform evidence to `#34`, close `#42`, and run `ndx-verify-phase P09` to clear `phase-fix-P09.md` and close `#43`.
2. Execute the physical Moshi trial on real hardware (recording client/OS versions, `32x16` portrait and rotated dimensions, transport, pause, and reconnect without poll bursts), attach sanitized evidence to `#19` and `#33`, and close both.
3. Run independent `ndx-verify-phase P04` at the current revision to clear `phase-fix-P04.md` and close `#20` (and `#21`).
4. Verify non-Linux packages on target runners and record explicit human public-beta promotion and visibility sign-off on `#34`, then close `#34`.
5. Run independent `ndx-verify-phase P07` to clear `phase-fix-P07.md` and close `#35`.
