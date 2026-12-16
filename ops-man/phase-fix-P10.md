# Phase Fix Ledger — P10

> **Current status.** P03, P04 and P06 have since passed independent package and isolated SSH review. The earlier provider blockers below are historical. Real fleet inspection, repeated pinned R7 tests and explicit human approval still own #65 and #66.

- **Phase:** `P10` — Consistent console and public beta
- **Pass:** 1
- **Reviewed UTC:** 2026-12-15T04:49:00Z
- **Reviewed revision:** `c897df00826815d67f9efa4623015dddd7c752e3` (`main`)
- **Verdict:** `NEEDS_FIXES`
- **Summary:** 1 open (external/human-approval blocker) · 0 verified fixed · 0 regressed (`P10-S01`–`P10-S03` `FIXTURES_AND_DOCS_CLEAN`)

## Slice audit

| Slice | Issue | GitHub state | Tested rev | Status | Notes |
| --- | --- | --- | --- | --- | --- |
| `P10-S01` | `#62` | CLOSED (`completed`) | `c897df0` | PASS | CLI usage, bare defaults, wiki pointer, and `--json` stderr isolation verified (`FIXTURES_AND_DOCS_CLEAN`). |
| `P10-S02` | `#63` | CLOSED (`completed`) | `c897df0` | PASS | Offline demo, wiki pointers, NDU branding/ASCII/narrow fallbacks, installer docs, and compatibility matrix verified (`FIXTURES_AND_DOCS_CLEAN`). |
| `P10-S03` | `#64` | CLOSED (`completed`) | `c897df0` | PASS | `check_cli.py`, `check_p08.py`, `check_p09.py`, `check_p10.py`, `check_console.py`, `check_actions.py`, and known-bad controls all pass (`FIXTURES_AND_DOCS_CLEAN`). |
| `P10-S04` | `#65` | OPEN | — | BLOCKED | Blocked on live fleet inspection, repeated pinned R7 load tests (gated on `#54`/`#55`, `#60`/`#61`, `#24`/`#30`/`#41`), and explicit human public-beta/visibility sign-off. |
| `P10-S05` | `#66` | OPEN | `c897df0` | BLOCKED | Independent fixture/doc review passed; phase exit remains open pending `P10-S04` (`#65`). |

## Open findings

- [ ] **F01** (`Blocker`) — **Slice:** `P10-S04` (`#65`), `P10-S05` (`#66`) · **Ref:** `ROADMAP.md` P10 exit gates / `PRD.md` NDU suite extension
  - **First seen:** Pass 1 (`c897df00826815d67f9efa4623015dddd7c752e3`) · **Last checked:** Pass 1 (`c897df00826815d67f9efa4623015dddd7c752e3`)
  - **Defect:** External live-provider/fleet qualification and explicit human public-beta sign-off are incomplete.
  - **Reproduce:** Check `ROADMAP.state.json` and open issues `#65` (`P10-S04`) and `#66` (`P10-S05`), plus upstream gates `#54`/`#55` (`P08-S07`/`P08-S08`), `#60`/`#61` (`P09-S05`/`P09-S06`), and `#24`/`#30`/`#41` (M0–M2).
  - **Expected vs observed:** `P10` exit requires real fleet inspection over live NDU `meshd` streams, repeated pinned R7 load tests (`scripts/benchmark.py` / `scripts/check_pinned.py`), and explicit human approval covering public history, private-data/secret audit, licensing, security review, anonymous standalone installation, platform coverage, update/rollback, and repository visibility change. Currently `#65` and `#66` are open awaiting those external qualifications and human sign-off.
  - **Required to close:** Complete `P08-S07`/`P08-S08`, `P09-S05`/`P09-S06`, and M0–M2 live gates; record real fleet inspection and repeated pinned R7 load test results on `#65`; attach explicit human public-beta and visibility-change sign-off on `#65`; close `#65`; then re-run `$ndx-verify-phase P10` on `#66`.

## Exit gate & known-bad control log (Pass 1)

| Gate | Passing check | Known-bad control | Expected vs observed failure | Result |
| --- | --- | --- | --- | --- |
| CLI alignment & `--json` isolation | `scripts/check_p10.py` (`CLI alignment and JSON isolation passed`), `scripts/check_cli.py`, `cargo test --locked --test cli` | Mixed stdout diagnostics on `--json`; missing wiki pointer on unusable human invocation | `parse_single_json` raises `JSONDecodeError`; `check_human_usage` raises `AssertionError` (`REJECTED`) | PASS |
| Terminal sizes & NDU branding fallbacks | `scripts/check_p10.py` (`80x24`, `120x40`, `70x20`, `90x52`, `--ascii --no-color`), `scripts/check_console.py` | Unguarded narrow-terminal overflow (missing `Resize to 80x24`) | `require_resize_msg` raises `AssertionError` (`REJECTED`) | PASS |
| Legacy/incompatible provider fallbacks & docs | `scripts/check_p10.py` (`none`, `partial`, `*-unsupported`, `*-major`, doc-to-binary examples), `scripts/check_p08.py`, `scripts/check_p09.py`, `scripts/check_actions.py` | Silent demo fallback on live no-provider read | `require_live_mode` raises `AssertionError` (`REJECTED`) | PASS |
| Real fleet inspection, pinned R7 load & public-beta sign-off | Pending (`#65`) | — | Blocked on `#54`/`#55`, `#60`/`#61`, `#24`/`#30`/`#41`, and human sign-off | BLOCKED |
