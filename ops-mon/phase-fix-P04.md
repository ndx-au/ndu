# Phase Fix Ledger — P04

- **Phase** P04 — Qualify Herdr and Moshi
- **Pass** 1
- **Reviewed UTC** 2026-12-14T23:52:25Z
- **Reviewed revision** `0f4857cbe4890a746d80ac46ddfecd064b9cab74` (`main`)
- **Verdict** `NEEDS_FIXES`
- **Summary** 1 open external qualification · 0 verified fixed · 0 regressed

## Slice audit

| Slice | Issue | GitHub state | Tested rev | Status | Notes |
| --- | --- | --- | --- | --- | --- |
| P04-S01 | [#16](https://github.com/ndx-au/ops-mon/issues/16) | CLOSED | 0f4857c | PASS | Full release workload repeated independently |
| P04-S02 | [#17](https://github.com/ndx-au/ops-mon/issues/17) | CLOSED | 0f4857c | PASS | Isolated installation, profiles, navigation and removal |
| P04-S03 | [#18](https://github.com/ndx-au/ops-mon/issues/18) | CLOSED | 0f4857c | PASS | Herdr 0.8.2 split and keyboard trial |
| P04-S04 | [#19](https://github.com/ndx-au/ops-mon/issues/19) | OPEN | 0f4857c | BLOCKED | No physical Moshi client |
| P04-S05 | [#20](https://github.com/ndx-au/ops-mon/issues/20) | OPEN | 0f4857c | BLOCKED | All available checks repeated, awaiting P04-S04 |

## Open findings

- [ ] **F01** (Blocker) — **Slice** P04-S04 (#19) · **Ref** [Moshi client gate](docs/clients.md#remaining-phone-trial)
  - **First seen** Pass 1 (`0f4857c`) · **Last checked** Pass 1 (`0f4857c`)
  - **Defect** Physical mobile qualification evidence is missing. No product failure was observed.
  - **Reproduce** Follow the phone trial with three synthetic aliases, logging every poll. Pause on host 2, rotate the device, disconnect for at least four intervals and return to the same persistent session.
  - **Expected vs observed** The gate requires genuine Moshi input, orientation and reconnect evidence. Only a CLI hook and a desktop OpenSSH/tmux rehearsal are available here.
  - **Required to close** Attach client and OS versions, both terminal sizes, transport, screenshots or observed readings, polling trace, resume and wrap behavior and clean quit to #19. Verify the counter advances without gaps or bursts, preserve selection and pause, then repeat independent review before closing #20.

## Verified fixed

None on this first pass.

## Exit gate & known-bad control log (Pass 1)

The independent build used a clean archive of `cf6c6fe`. Its application, tests and examples are identical to the reviewed revision. See [independent evidence](https://github.com/ndx-au/ops-mon/issues/20#issuecomment-7717947989) for commands and workload boundaries.

| Gate | Passing check | Known-bad control | Expected vs observed failure | Result |
| --- | --- | --- | --- | --- |
| Release cost | 600.003s, 3002 resource samples, 0.643% of one core, 3240 KiB peak RSS, 9.30 ms p95 over 100 inputs and 8.76 ms to first frame | Inject 150 ms delay and continuous redraw separately | Both rejected, 169.60 ms p95 and 40,320 bytes on unchanged help | PASS |
| Standalone | Four examples and two guide profiles, three live PTYs, clean removal | Stale limit equal to refresh | Exit 2 without collection in both launch modes | PASS |
| Herdr | Verified running Herdr 0.8.2, split, 40×12 resize, selection and clean exit | Missing provenance and key sent to neighboring shell | Both rejected, selection changed only after refocusing | PASS |
| Moshi | Desktop rehearsal only, counter 2 → 5 over 3.4 seconds | Frozen, missing and burst polls | All rejected, no physical client evidence | BLOCKED |
