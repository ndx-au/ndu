# Phase Fix Ledger — P07

- **Phase:** `P07` — Terminal experience and public beta
- **Pass:** 1
- **Reviewed UTC:** 2026-12-15T04:42:00Z
- **Reviewed revision:** `ecfdaed261f05c062f75278375059525d0d65fea` (`main`, code at `fb95465abb65dd3ce7bc0274477a1417dae4efe2`)
- **Verdict:** `NEEDS_FIXES` (`PARTIAL_WITH_BLOCKERS` — 0 actionable local defects; 2 unresolvable external blockers)
- **Summary:** 2 open (external blockers) · 0 verified fixed · 0 regressed

## Slice audit

| Slice | Issue | GitHub state | Tested rev | Status | Notes |
| --- | --- | --- | --- | --- | --- |
| `P07-S01` | `#30` | CLOSED (`completed`) | `fb95465abb65dd3ce7bc0274477a1417dae4efe2` | PASS | CLI help/wiki, `--sample` JSON, bare-local 0 net sockets, `80x24`/`40x12`/`32x16`/`20x6` branding & fallbacks, and docs independently verified. |
| `P07-S02` | `#31` | CLOSED (`completed`) | `fb95465abb65dd3ce7bc0274477a1417dae4efe2` | PASS | `performance.py --smoke`, `check()` 8/8 known-bad controls, `herdr 0.8.2` split-pane trial, and `q`/`SIGINT`/`SIGTERM` clean shutdown + lease cleanup independently verified. |
| `P07-S03` | `#32` | CLOSED (`completed`) | `fb95465abb65dd3ce7bc0274477a1417dae4efe2` | PASS | Licensing (`77` crates), static security scan, git history secret scan, `git archive` standalone build + Linux tarball install/rollback, doc-vs-binary parity (`19` schema fields), and `PRIVATE` visibility independently verified. |
| `P07-S04` | `#33` | OPEN | — | BLOCKED (External) | Physical Moshi client hardware unavailable on this Linux host (retains `#19`/`#20`). |
| `P07-S05` | `#34` | OPEN | — | BLOCKED (External) | Non-Linux target runners unavailable; human public-beta promotion & visibility sign-off pending. |
| `P07-S06` | `#35` | OPEN | `ecfdaed261f05c062f75278375059525d0d65fea` | OPEN | Independent local verification passed; remains open until `P07-S04` (`#33`), `P07-S05` (`#34`), and retained `P04` (`#19`/`#20`) close. |

## Open findings

### Actionable local defects

None.

### Unresolvable external blockers

- [ ] **F01** (`Blocker`, external hardware) — **Slice:** `P07-S04` (`#33`, preserves `#19`/`#20`) · **Ref:** `docs/clients.md` / Physical Moshi gate
  - **First seen:** Pass `1` (`ecfdaed261f05c062f75278375059525d0d65fea`) · **Last checked:** Pass `1` (`ecfdaed261f05c062f75278375059525d0d65fea`)
  - **Defect:** Real physical Moshi `32x16` portrait, orientation change, single-character navigation, pause, and persistent-session reconnect trial has not been executed because physical Moshi hardware is unavailable on this Linux build host.
  - **Reproduce:** Inspect `gh issue view 33` and `docs/clients.md`; no physical Moshi client is attached to this host.
  - **Expected vs observed:** Expected live physical Moshi session evidence (`client version`, `device/OS`, `32x16` portrait and rotated orientation, reconnect without queued poll burst); observed simulated `32x16` PTY fallback pass only, which cannot substitute for physical Moshi.
  - **Required to close:** Execute the trial on real physical Moshi hardware, record client version, device/OS, dimensions, and sanitized session evidence on `#33` (and cross-reference `#19`/`#20`), then close `#33`.

- [ ] **F02** (`Blocker`, external platform & human sign-off) — **Slice:** `P07-S05` (`#34`) · **Ref:** `PRD.md` (`NDU suite extension · approved scope`)
  - **First seen:** Pass `1` (`ecfdaed261f05c062f75278375059525d0d65fea`) · **Last checked:** Pass `1` (`ecfdaed261f05c062f75278375059525d0d65fea`)
  - **Defect:** Non-Linux platform packages (e.g., macOS) have not been built/install/update/rollback-verified on target runners, and explicit human sign-off for public-beta promotion and repository visibility change has not been granted (`PRIVATE` preserved).
  - **Reproduce:** Inspect `gh issue view 34` and `gh repo view ndx-au/ops-mon --json visibility,isPrivate`.
  - **Expected vs observed:** Expected non-Linux target package verification outputs/checksums and explicit human public-beta approval; observed Linux `x86_64` verification only and `visibility: PRIVATE`.
  - **Required to close:** Verify non-Linux packages on target runners/hardware, record explicit human public-beta promotion and visibility sign-off on `#34`, and close `#34`.

## Verified fixed (awaiting full phase clearance)

None.

## Exit gate & known-bad control log (Pass 1)

| Gate | Passing check | Known-bad control | Expected vs observed failure | Result |
| --- | --- | --- | --- | --- |
| Build, lint & tests | `cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked` (`36` unit + `15` integration) | — | — | PASS |
| CLI wiki & machine output | `--help` + 9 invalid invocations (`exit 2`, `Usage:`, `Example:`, wiki URL); `--sample` valid JSON without `0x1b`; bare PTY `0` net sockets | CLI contract check on output missing `Example:`; `\x1b` escape check on `--sample` | Expected `AssertionError: missing Example:` and escape detection; observed both rejected | PASS |
| Branding & narrow fallbacks | `pyte` PTY: `80x24` (`NDU · OPS MON`), `40x12` (`NDU - OPS MON`), `32x16` (`OPS MON`), `20x6` (`Resize 24x8  q quit`) | — | — | PASS |
| R5 benchmark & thresholds | `tests/performance.py --smoke` (`0.583%` CPU, `3,304 KiB` RSS, `12.32 ms` first frame, `20.88 ms` p95, `0` unchanged bytes, `idle_fds [6, 6]`) | `perf.check()` with 8 isolated violations (`first_ms=1000`, `unchanged_bytes=1`, `key_p95_ms=100`, `cpu_percent=1.0`, `peak_kib=32768`, `rss_drift_kib=1024`, `children=[0,5]`, `idle_fds=[6,7]`) | Expected `AssertionError` for all 8; observed 8/8 rejected | PASS |
| Herdr & clean shutdown | Isolated `herdr 0.8.2` split (`w1:p1`/`w1:p2`, `GRID 1/4` -> `RIGHT_OK` -> `GRID 2/4` -> `FOCUS 2/4` -> `GRID 2/4` -> `q`); `q`/`SIGINT`/`SIGTERM` remove `lease` | Retained `lease` file check | Expected retained `lease` file detected; observed detected | PASS |
| Public-beta audit & doc parity | `77` crates licensed, `0` secrets/wildcards, `git archive` standalone build + Linux tarball install/rollback, `19` schema fields & `4` examples valid, `PRIVATE` preserved | Doc/binary parity check with `--bogus-flag` | Expected `AssertionError: Doc/binary flag mismatch: ['--bogus-flag']`; observed rejected | PASS |
| Physical Moshi & non-Linux/human beta | `P07-S04` (`#33`) & `P07-S05` (`#34`) | — | Blocked by unavailable physical Moshi hardware, non-Linux runners, and pending human sign-off | BLOCKED (External) |
