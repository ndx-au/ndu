# Phase Fix Ledger — P02

- **Phase** `P02` — Mesh v1 contracts and fixtures
- **Pass** 1
- **Reviewed UTC** 2026-12-15T15:23:36Z
- **Reviewed revision** `c7a8ebbd95a12945231156b9de5b54195c86ff8f` on `full-auto/root-20261216`
- **Verdict** `NEEDS_FIXES`
- **Summary** 1 open, 1 verified fixed

## Slice audit

| Slice | Issue | GitHub state | Status at reviewed revision |
| --- | --- | --- | --- |
| P02-S01 | [#11](https://github.com/ndx-au/ndu/issues/11) | Closed | Pass. Hosted isolation restored. |
| P02-S02 | [#12](https://github.com/ndx-au/ndu/issues/12) | Closed | Pass. Freshness, limits, and summary schema tests pass. |
| P02-S03 | [#13](https://github.com/ndx-au/ndu/issues/13) | Closed | Pass. All fixture classes and expected normalization pass. |
| P02-S04 | [#21](https://github.com/ndx-au/ndu/issues/21#issuecomment-7739959647) | Reopened | Fail. Simulator omits required observations. |
| P02-S05 | [#22](https://github.com/ndx-au/ndu/issues/22) | Closed | Pass. Both decoders agree on all 44 fixtures. |
| P02-S06 | [#14](https://github.com/ndx-au/ndu/issues/14) | Closed | Pass. Four passive adapters pass and the PATH trap catches a seeded call. |
| P02-S07 | [#23](https://github.com/ndx-au/ndu/issues/23) | Closed | Artifact and link checks pass. Rerun published budget comparison after F01 is corrected. |
| P02-S08 | [#24](https://github.com/ndx-au/ndu/issues/24#issuecomment-7739961683) | Open | Integrated phase gate held by F01. |

## Open findings

- [ ] **F01** (Major) · **Slice** P02-S04 ([#21](https://github.com/ndx-au/ndu/issues/21#issuecomment-7739959647)) · **Ref** `protocol/fake_peer.py`
  - First seen and last checked on Pass 1 at `c7a8ebbd95a12945231156b9de5b54195c86ff8f`.
  - The simulated replay count is constant, the malformed count increments without validation, and the rate calculation omits reconnect retries.
  - In a disposable copy, save the full stalled-peer frame from the last pre-outage pop. At step 20, after setting the new session ID and before delivering its full snapshot, push and pop the saved frame. Assert that the popped frame has the old session ID. Run `python3 -B protocol/test_fake_peer.py FakePeerTests.test_8_peer_10min_simulation_meets_budget_and_isolation` and compare the output of `python3 -B protocol/fake_peer.py --seed 42 --peers 8 --duration-s 600 --cadence-s 5` against an unmodified checkout.
  - The seeded replay must fail the decisive test or change the report. The suite instead exited 0, and the reports were byte-identical.
  - Coordinate the fix through [P07-S04](https://github.com/ndx-au/ndu/issues/28). Observe session and sequence from actual deliveries, send invalid frames through real validation, and account for nonzero scheduled retry bytes. Independently verify that an injected replay, acceptance of the malformed input, and omitted retry category fail the revised check. Update the measured compatibility notes and rerun the full gate before closing P02.

## Verified fixed

- [x] Hosted network namespace setup in P02-S01. Both local namespace modes and the [exact-revision hosted job](https://github.com/ndx-au/ndu/actions/runs/49574322138) pass. Removing isolation fails the child namespace guard and the positive test.

## Exit gate and control log

| Gate | Baseline check | Seeded control | Observed |
| --- | --- | --- | --- |
| Namespace isolation | Both modes pass 7/7 | Run the decisive child without a new namespace | Test exits 1 with the namespace guard diagnostic. |
| Version, command and duplicate rejection | Both decoders agree with the 44-fixture manifest | Feed checked-in invalid versions, command and duplicate key | Both reject with exact reasons and empty stdout. |
| Unknown vs zero | Fixture normalization passes | Add omitted CPU as zero in expected output | Original fixture test exits 1. |
| Healthy peer threshold | Report 63.417 B/s with baseline accounting | Add 2500 bytes per interval | Original budget assertion fails at 563.417 B/s. |
| Failure and recovery simulation | Report 120 malformed rejects and zero replay | Deliver a saved full frame from the old session | Integration test and report remain unchanged. F01. |
| Passive adapters | Four adapters pass and traps record zero invocations | Invoke the PATH trap from the adapter scratch copy | Original trap check exits 1. |
| Checksums and sample | 102 artifacts pass, example digest unchanged | Append a byte to a covered fixture | Checksum verification exits 1. |

Full check counts and exact hosted runs are recorded on [P02-S08](https://github.com/ndx-au/ndu/issues/24#issuecomment-7739961683).
