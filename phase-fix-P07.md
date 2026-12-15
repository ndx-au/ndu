# Phase Fix Ledger — P07

- **Phase** `P07` · Transport budgets and compatibility vectors
- **Pass** 1
- **Reviewed revision** `88a004bdcd72f3fab77fe51d8b3c5fbdeef1ae9b` · `full-auto/root-20261216`
- **Verdict** `NEEDS_FIXES`
- **Summary** Three new open findings, zero verified fixed, zero previous findings regressed.

## Slice audit

| Slice | Issue | GitHub state | Status at reviewed revision |
| --- | --- | --- | --- |
| P07-S01 | [#25](https://github.com/ndx-au/ndu/issues/25) | Closed as completed | The documented encoding comparison reproduces. |
| P07-S02 | [#26](https://github.com/ndx-au/ndu/issues/26#issuecomment-7740160832) | Reopened | Indexed fixtures agree. A valid small CPU fraction yields different canonical bytes. |
| P07-S03 | [#27](https://github.com/ndx-au/ndu/issues/27#issuecomment-7740162334) | Reopened | Unsupported major, oversized and retired-session fixtures pass individually. Compound rejection differs, and the simulation misses active-session replay. |
| P07-S04 | [#28](https://github.com/ndx-au/ndu/issues/28#issuecomment-7740159200) | Reopened | Traffic accounting passes. A seeded replay remains invisible to the decisive test. |
| P07-S05 | [#29](https://github.com/ndx-au/ndu/issues/29) | Open | Independent gate held pending F01–F03. |

## Open findings

- [ ] **F01** (Major), P07-S03 and P07-S04, `protocol/fake_peer.py` and `protocol/test_fake_peer.py`. First seen and last checked on pass 1 at `88a004b`. In a scratch archive, replace the peer 0 delivery at step 20 with the actual prior frame at sequence 19 using `_wire(_summary(peer_ids[idx], sessions[idx], step - 1, idx))` immediately after `delivered = queue.pop_latest()`. The decisive test still exits 0, and `cmp` shows the full report is unchanged. It claims 120 healthy samples although one current sample was replaced with the previous frame. Derive the delivery and replay outcomes from actual decoded sequences for each peer across ordinary sampling, gaps and recovery. Repeat the same decisive test with active-session and retired-session replay. [Reproduction and next action](https://github.com/ndx-au/ndu/issues/28#issuecomment-7740159200)
- [ ] **F02** (Major), P07-S02, `protocol/decode.py` and `src/mesh.rs`. First seen and last checked on pass 1 at `88a004b`. In a temporary copy of the summary fixture, change only the Ops Mon CPU fraction to JSON number `1e-7` and run both summary decoder CLIs. They exit 0 but Python emits `1e-07` where Rust emits `1e-7`. The normal parity test compares exact stdout bytes. Align canonical exponent output and add an indexed valid vector and formatting-drift control. [Reproduction and next action](https://github.com/ndx-au/ndu/issues/26#issuecomment-7740160832)
- [ ] **F03** (Major), P07-S03, version and depth checks in `protocol/decode.py` and `src/mesh.rs`. First seen and last checked on pass 1 at `88a004b`. In a temporary summary copy, set version to 2 and add an `extra` field with zero nested inside 34 arrays. Both CLIs return 2 with empty stdout. Python reports `unknown-version`; Rust reports `oversized`. Define precedence for compound rejection, keep bounded parsing, and add a parity vector proving the common result. [Reproduction and next action](https://github.com/ndx-au/ndu/issues/27#issuecomment-7740162334)

## Exit gate and known-bad controls

| Gate | Baseline | Seeded control and result |
| --- | --- | --- |
| Version parity | Both reject the indexed v2 summary and subscription | Allow v2 in the Python copy. Normal parity exits 1 on `0 != 2`. Compound case remains F03. |
| Decoded limit | Indexed 4097-byte charge and compact scalar expansion reject as oversized | Raise only Python's decoded limit to 8192. Normal parity exits 1 on `private-field` versus `oversized`. |
| Canonical fixture parity | 61 indexed fixtures agree | Change expected discarded count in the five-second fixture. Normal parity exits 1 on stdout difference. Valid small-exponent case remains F02. |
| Retirement and latest-only | Indexed rejected retired frame and original simulation report agree | Disable retired-session pruning in the Python copy. Normal parity exits 1 on extra delivery. Seed a healthy same-session repeat in the simulation. Test exits 0 and report is unchanged (F01). |
| Malformed peer | Decoder rejects all 120 modeled inputs | Suppress decode and retain the rest of the workload. Decisive simulator test exits 1 on `0 != 120`. |
| Byte threshold and accounting | 71.2166667 B/s per healthy peer, 344 separate startup bytes, 600 virtual seconds | Inject 2,500 padding bytes per ping. Decisive test exits 1 at 573.0166667 B/s. Independently stop discovery transmission, responses to keepalives and all retry accounting, once each. Decisive test exits 1 on each missing count. |

The retained example digest is `fafb32a6a7b526ab48c2dd40fca45ab797d0aff627081de5e41af97626c4adf5`. All 134 protocol artifacts match the manifest. Shell lint, seven Rust tests, 33 protocol tests and 24 installer tests pass. The measured traffic is serialized simulated application bytes. Live socket and network qualification belongs to later phases.
