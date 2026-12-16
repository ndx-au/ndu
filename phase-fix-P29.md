# Phase Fix Ledger — P29

- **Phase** `P29` · Live provider integration
- **Pass** 1
- **Reviewed revision** `4ab1f27` (signed candidate, Linux x86-64)
- **Verdict** `NEEDS_FIXES`
- **Summary** 3 open verification findings · 0 P29 findings verified fixed · 0 regressions

| Slice | Issue | State | Result |
| --- | --- | --- | --- |
| P29-S01 | [#170](https://github.com/ndx-au/ndu/issues/170) | Open | Real CPU and memory from installed binaries reached both brokers. Remote CPU independent window correlation and the full workload series remain open. |
| P29-S02 | [#171](https://github.com/ndx-au/ndu/issues/171) | Open | Owner-scoped automatic ingress, projection, expiry, standalone and restart passed. The real-provider mixed-version and stalled-source boundaries need coverage. |
| P29-S03 | [#172](https://github.com/ndx-au/ndu/issues/172) | Open | Real passive Sleepi observations and restart passed. Pending-read cancellation and the mixed-version and expiry controls need coverage. |
| P29-S04 | [#173](https://github.com/ndx-au/ndu/issues/173) | Open | Two installed brokers qualified live routing on loopback. Full integrated controls and component handoffs remain open. |

## Open findings

- [ ] **F01** · #170, #173 · Pass 1 at `4ab1f27`. Measure the remote CPU series against the same independent OS sample windows across warmup, idle, load, allocation and release. Verify the disabled producer, sampler ownership and cleanup through both installed viewers.
- [ ] **F02** · #171, #172 · Pass 1 at `4ab1f27`. Challenge the installed passive paths with expired, unsupported and held inputs while a healthy sibling remains live. Record age and cancellation timings, and perform the component launch and state transition checks.
- [ ] **F03** · #173 · Pass 1 at `4ab1f27`. Exercise the installed viewers and integrated slow-reader, queued-intermediate, retained-sampler and broker-independent local controls in the same gate as the live providers. Include current-revision evidence on each owning issue.

[Retest commands and observations](docs/ux/providers-retest.md)
