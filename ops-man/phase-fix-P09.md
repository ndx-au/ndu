# Phase Fix Ledger — P09

> **Current status.** P14 independently verified a real local Linux observer socket and two Ops Man viewers receiving live Resource Cop telemetry. The earlier upstream-unmapped observation below is historical. The remaining evidence is the pinned, approved LAN or tailnet trial and independent review in #60 and #61.

- **Phase:** `P09` — Read-only mesh floor view
- **Pass:** 1
- **Reviewed UTC:** 2026-12-15T04:30:51Z
- **Reviewed revision:** `b81baa5b8f0eae57084313ae70473bd3765e6476` (`main`)
- **Verdict:** `NEEDS_FIXES`
- **Summary:** 1 open · 0 verified fixed · 0 regressed (`#56`–`#59` `FIXTURES_CLEAN`; externally blocked on `ndx-au/ndu` P02/P03)

## Slice audit

| Slice | Issue | GitHub state | Tested rev | Status | Notes |
| --- | --- | --- | --- | --- | --- |
| `P09-S01` | `#56` | CLOSED (`completed`) | `b81baa5b8f0eae57084313ae70473bd3765e6476` | PASS (fixture-only) | `09d0941` schema decoding, 16 KiB ceiling, unknown/raw field & major-version rejection, omitted=null, monotonic `(peer, session)` seq & expiry. |
| `P09-S02` | `#57` | CLOSED (`completed`) | `b81baa5b8f0eae57084313ae70473bd3765e6476` | PASS (fixture-only) | Zero default listeners/discovery; explicit `--mesh` bounded 1-frame slot, capped jittered backoff, clean teardown, redirect/endpoint rejection. |
| `P09-S03` | `#58` | CLOSED (`completed`) | `b81baa5b8f0eae57084313ae70473bd3765e6476` | PASS (fixture-only) | Deterministic `--mesh --json` stdout, `mesh-8peers` partial/stale/malformed handling, `80x24` & `120x40` PTY parity (`--ascii`, `NO_COLOR=1`). |
| `P09-S04` | `#59` | CLOSED (`completed`) | `b81baa5b8f0eae57084313ae70473bd3765e6476` | PASS (fixture-only) | Distinct `local`/`ssh`/`replay`/`mesh` namespaces, duplicate-label isolation (`mesh-duplicate`), zero mesh-to-action routing while local controls work. |
| `P09-S05` | `#60` | OPEN | — | BLOCKED | Externally blocked on `ndx-au/ndu` P02 (`#11`–`#14` open) and NDU P03 (not yet mapped/composed). |
| `P09-S06` | `#61` | OPEN | `b81baa5b8f0eae57084313ae70473bd3765e6476` | BLOCKED | Independent fixture/local checks pass (`FIXTURES_CLEAN`); `PHASE_CLEAN` withheld until `P09-S05` (`#60`) completes against live `meshd`. |

## Open findings

- [ ] **F01** (`Blocker`) — **Slice:** `P09-S05` (`#60`) / `P09-S06` (`#61`) · **Ref:** `ROADMAP.md` P09 Exit gates
  - **First seen:** Pass 1 (`b81baa5b8f0eae57084313ae70473bd3765e6476`) · **Last checked:** Pass 1 (`b81baa5b8f0eae57084313ae70473bd3765e6476`)
  - **Defect:** Live `meshd` stream qualification for `P09-S05` (`#60`) is blocked externally because `ndx-au/ndu` P02 (`#11`–`#14`) is still open and NDU P03 is unmapped. Earlier external/gate issues (`#14`, `#16`, `#23`, `#24`, `#29`, `#30`, `#39`, `#41`, `#54`, `#55`) remain open and untouched.
  - **Reproduce:** Check `ndx-au/ndu` issues `#11`–`#14` (`open`) and `ndx-au/ops-man` `#60` / `#61` (`open`).
  - **Expected vs observed:** Pinned NDU `meshd` live stream qualified on approved LAN/tailnet interfaces with R7 measurements before posting `PHASE_CLEAN`; currently only pinned `09d0941` fixture and local Unix socket simulator checks can run.
  - **Required to close:** Wait for `ndx-au/ndu` P02 (`#11`–`#14`) and P03 to ship a pinned `meshd` release, execute `P09-S05` (`#60`) against live `meshd` streams, close `#60`, and re-run `$ndx-verify-phase P09` for `#61`.

## Verified fixed (awaiting full phase clearance)

None.

## Exit gate & known-bad control log (Pass 1)

| Gate | Passing check | Known-bad control | Expected vs observed failure | Result |
| --- | --- | --- | --- | --- |
| Build, lint & unit/CLI tests | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (20 passed), `cargo build --release` | Unit tests in `mesh::protocol::tests` and `mesh::sub::tests` | Oversized, unknown/forbidden raw fields, major v2, `NaN`, out-of-range units, and unexpected endpoints/redirects rejected | PASS |
| Summary validation (`P09-S01`) | `check_cli.py`, `check_p09.py` (`demo`) | `omitted counter mapped to 0` | Rejected with `AssertionError` | PASS (fixture-only) |
| Bounded subscription (`P09-S02`) | `check_p09.py` (`status --json`, live Unix socket, redirect, >16 KiB, raw `hostname`, bad endpoints) | `mesh listener/source on default invocation` | Rejected with `AssertionError` | PASS (fixture-only) |
| CLI/TUI parity & 8-peer mesh (`P09-S03`) | `check_p09.py` (`mesh-8peers` CLI + PTY `80x24`/`120x40`, `--ascii`, `NO_COLOR=1`), `check_console.py` | `check_console.py` (`wake on refresh`, `identity swap`, `incorrect unit`, `missing as zero`, `blocking on hung provider`) | All rejected | PASS (fixture-only) |
| Identity isolation & negative controls (`P09-S04`) | `check_p09.py`, `check_actions.py`, direct `--fixture mesh-duplicate`, `mesh-outage`, `none`, cross-namespace CLI flags | `mesh selection routing to local action`, `check_actions.py` controls | Rejected (`AssertionError` / exit `2`) | PASS (fixture-only) |
| Live `meshd` qualification (`P09-S05`, `P09-S06`) | Blocked (`ndx-au/ndu` `#11`–`#14` open, P03 unmapped) | `PHASE_CLEAN` withheld while `#60` is open | Phase remains open (`NEEDS_FIXES` / `F01`) | BLOCKED (external) |
