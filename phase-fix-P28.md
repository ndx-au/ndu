# Phase Fix Ledger — P28

- **Phase** `P28` · First-use baseline and shared contracts
- **Pass** 2
- **Reviewed UTC** 2026-12-16T13:46:57Z
- **Reviewed revision** `93601e26d0ff7149baa2d304d6b7f80d0ce554f6` · `main`
- **Verdict** `PHASE_CLEAN`
- **Summary** 0 open · 0 newly opened · 2 verified fixed · 0 regressed

## Slice audit

| Slice | Issue | Status | Pass 2 evidence |
| --- | --- | --- | --- |
| P28-S01 | [#149](https://github.com/ndx-au/ndu/issues/149) | PASS | Release-pinned alpha.6 installation and terminal and loopback observations reproduced. |
| P28-S02 | [#150](https://github.com/ndx-au/ndu/issues/150) | PASS | All 48 protocol tests passed. Candidate and rejected LAN routes permitted discovery and withheld publication. |
| P28-S03 | [#154](https://github.com/ndx-au/ndu/issues/154) | PASS | Both slice checks and known-bad controls independently passed. |

## Verified fixed

- [x] **F01** · Pass 2 verified the demo provenance comes from the actual command and fixture metrics match the configured broker input. The same assertions reject live labels on demo and fixture evidence and measured zero in place of a missing reading.
- [x] **F02** · Pass 2 independently evaluated saved LAN consent with candidate, rejected and validated routes. Only validated LAN routes published. The protocol vectors also rejected publication on mismatched or withdrawn consent.

## Pass 2 exit gate evidence

Debian 13 x86-64 with Python 3.13. Exported the exact signed tree with `git archive 93601e2` into private scratch. The shared checkout contained unrelated changes. GitHub `main` was `1b2145dbd4038f87395adbff50588bf598d08219` at review start.

- The [documented baseline command](docs/ux/m7-baseline.md) verified the pinned release, local UI warmup, attribution and readiness and captured the expected missing and partial provider states. Loopback owner IPC and TCP both returned unavailable, fixture 44.5% and fixture zero. The live-label and zero-substitution controls failed the same observation assertions.
- `cd protocol && python3 -B -m unittest discover -p 'test_*.py'` passed 48 tests. The decoder rejected an otherwise valid projection with a private field. Policy and ownership examples rejected nonvalidated publication, mismatched or withdrawn consent and first-owner teardown.
- `python3 -B scripts/test_dev_utils.py` passed 25 tests. `sh -n install.sh` and `shellcheck install.sh` passed.
- P29 covers live projection. P30 covers integrated scope, consent and lifecycle. P31 covers installer first use and diagnostics. P32 and the component maps cover candidate and field qualification.

## Pass 1 history

Pass 1 reviewed `5a55bbffe268c51b3ff0c75a3aac18f2e9e5a99e` on 2026-12-16T13:22:49Z and recorded two open findings.

## Slice audit

| Slice | Issue | GitHub state | Status | Notes |
| --- | --- | --- | --- | --- |
| P28-S01 | [#149](https://github.com/ndx-au/ndu/issues/149) | OPEN | FAIL | Clean alpha.6 baseline reproduced. F01 affects the required provenance assertion. |
| P28-S02 | [#150](https://github.com/ndx-au/ndu/issues/150) | OPEN | FAIL | All 48 protocol tests passed. F02 exposes a contradiction between the executable LAN policy and the prose contract. |
| P28-S03 | [#154](https://github.com/ndx-au/ndu/issues/154) | OPEN | FAIL | Independent gate depends on F01 and F02. |

## Open findings

- [ ] **F01** (Major) · **Slice** P28-S01 [#149](https://github.com/ndx-au/ndu/issues/149) · `scripts/m7-baseline.py:188`, `scripts/m7-baseline.py:218`
  - **First seen / last checked** Pass 1, `5a55bbf`.
  - **Defect** The passing demo and fixture checks do not establish the provenance they report. The demo matches content such as `indexer` and `compile`, then prints “labeled read-only demo.” The mesh check annotates the frame using a literal `"fixture"`, and its negative case compares the same frame using a different literal.
  - **Reproduce** Run the command in `docs/ux/m7-baseline.md` with fresh isolated directories. Strip ANSI control sequences from `demo.pty` and look for fixture and demo labels. Inspect the passing and negative `observe()` calls.
  - **Expected and observed** The issue requires evidence that the transcript labels fixture metrics as fixture and that a demo mislabeled live fails the same assertion. The actual demo capture contained `read-only`, `indexer` and `compile` but neither `fixture` nor `demo`. The workflow passed. The mesh runtime frame supplies the CPU value while the caller supplies its source label.
  - **Required to close** Record the historical display accurately. Verify positive provenance from observed data or a labeled evidence transcript grounded in the command and broker configuration. Use that assertion to reject an otherwise matching transcript mislabeled live. Preserve the existing v1 wire format.

- [ ] **F02** (Major) · **Slice** P28-S02 [#150](https://github.com/ndx-au/ndu/issues/150) · `protocol/test_participation.py:27`, `protocol/participation-v1-vectors.json` (`approved-lan`)
  - **First seen / last checked** Pass 1, `5a55bbf`.
  - **Defect** The executable example treats saved approval for the current LAN as sufficient to publish. The written contract limits publication to validated eligible routes and suspends activity when required validation is lost.
  - **Reproduce** From `protocol/`, import `policy` from `test_participation`. Compare `policy({"network":"A","decisions":{"A":"allow"},"interface":"lan","route":route})["lan"]` for `candidate`, `rejected` and `validated`.
  - **Expected and observed** Only a validated eligible route can publish. All three returned `publish`. The passing `approved-lan` vector omits route validation and expects publication.
  - **Required to close** Model consent and route validation independently. Demonstrate validated publication and reject publication for a candidate or rejected route even with saved consent. Keep the mismatched-network and withdrawn-consent controls.

## Exit gate and known-bad controls

Debian 13 x86-64 and Python 3.13.5. The source was exported from the reviewed commit into a private scratch directory because the shared checkout contained unrelated edits. Git reported a good SSH signature for NDX Agent. At review start the live `origin/main` was `1b2145dbd4038f87395adbff50588bf598d08219`.

The repository checks passed with `python3 -B scripts/test_dev_utils.py` (25 tests), `sh -n install.sh` and `shellcheck install.sh`.

| Gate | Passing check | Known-bad result |
| --- | --- | --- |
| Clean install and local observation | Documented alpha.6 binaries-only run. Doctor passed with absent provider sockets. Ops Mon warmed from `?` to numeric CPU at 80×24 and 132×42 and exercised focus and help. Resource Cop listed process groups while the daemon and history were unavailable. | Demo label assertion missing, F01. |
| Missing and partial provider | Ops Man resources and events were unavailable. Diagnostics opened. Demo and replay showed their synthetic workloads, and replay exposed uncertain ordering. Sleepi init produced offline defer while runtime was unreachable, summary empty and the Ops Man service row unreachable. | Demo label assertion missing, F01. |
| Isolated discovery and reporting | Validated loopback route. First owner IPC and loopback TCP frames showed unavailable, 44.5% and measured zero across the three cases. | The observation equality rejected zero substituted for missing. It rejected the explicitly supplied `live` string, with the evidence limitation in F01. |
| Policy, projection, status and ownership | `cd protocol && python3 -B -m unittest discover -p 'test_*.py'` passed 48 tests. Private field in an otherwise valid frame was rejected by the decoder. The mismatched-network and first-owner-leaves checks rejected publication and teardown respectively. | Approved LAN with candidate or rejected route still published, F02. |

P29 owns live provider projection and wire checks. P30 owns scope, consent and lifecycle checks. P31 owns first-use and diagnostic checks. P32 and the linked component phases own candidate and field qualification.
