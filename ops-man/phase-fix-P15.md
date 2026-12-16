# Phase Fix Ledger — P15

- **Phase** · P15 — Bind confirmed Sleepi actions to the daemon and wait
- **Pass** · 1
- **Reviewed UTC** · 2026-12-16T00:38:04Z
- **Reviewed revision** · `da3763258795bf85d93e436e7e06001af57cd3be` (draft PR #79)
- **Verdict** · `NEEDS_FIXES`
- **Summary** · 1 open, 0 verified fixed, 0 regressed

## Slice audit

| Slice | Issue | GitHub state | Tested revision | Status | Notes |
| --- | --- | --- | --- | --- | --- |
| P15-S01 | #83 | CLOSED | `da37632` with package `2386311` | PASS | Normal CLI action and both PTY confirmation suites passed. Exact hosted checks green. |
| P15-S02 | #84 | OPEN | `2386311`, prior debug `f857bdf` | FAIL | Installed pins, ordinary confirmation and positive replacement checks verified in retained records. Same-check control provenance remains open. |
| P15-S03 | #85 | OPEN | `da37632` | FAIL | Independent confirmation suite passed. Decisive independent comparisons await F01. |

## Open findings

- [ ] **F01** (Major) · **Slice** P15-S02 (#84) · **Gate** Final same-check control
  - **First seen and last checked** · Pass 1 at `da37632`.
  - **Evidence gap** · The packaged `2386311` checks show two native refusals with one dispatch and unchanged replacement state. The earlier `f857bdf` debug summary shows two accepted dispatches and changed state in its controls. Its fields match the strengthened harness shape. The archive omits the exact harness revision and the detailed observations needed to apply the final acceptance assertions again. Sleepi's independent archive separately repeats the two positive replacement cases and retains a copy of the earlier debug control summary.
  - **Expected and observed** · #84 permits an old-dispatch comparison or a controlled mutation. Either choice must demonstrate the same final state checks reject both control cases after the real native provider receives the action. Positive packaging evidence is complete. Equivalent control evidence is unverified, and the current historical-package harness requires the newer action arguments.
  - **Required to close** · Publish the exact executable and harness revisions and digests, dispatch and provider result, and before/after assertion evidence from an eligible disposable comparison. Then independently repeat the decisive checks for #85.
  - [Issue evidence](https://github.com/ndx-au/ops-man/issues/84#issuecomment-7754811429) · [Independent gate](https://github.com/ndx-au/ops-man/issues/85#issuecomment-7754811896)

## Exit gate and control log

| Gate | Passing evidence | Control | Result |
| --- | --- | --- | --- |
| Ordinary action paths | Checksum-verified extracted package with `scripts/check_actions.py` at `da37632`, Linux x86-64, Python 3.12. CLI and 80×24 / 120×40 PTY passed. | Six fixture trace controls rejected, including changed wait generation and duplicate dispatch. | PASS |
| Installed provider comparison | Exact release refused both changed targets, one dispatch each, replacement intact. Both installed runtimes previously passed ordinary confirmation. | Earlier debug controls reached the provider and changed the replacement. Final same-check evidence remains open. | OPEN |
