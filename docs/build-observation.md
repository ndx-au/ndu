# Observing Rust builds on the Debian worker

This is a private operator procedure for approved development workloads. The standalone [ndu-build worker](https://github.com/ndx-au/ndu-build/tree/536ace8) serializes cooperating Cargo calls on a single host. It does not provide upload, delegation or a scheduler. Keep private builds on approved private workers. Never use its public CI to process suite snapshots.

## Admit work when the worker is ready

Check [the operator record](https://github.com/ndx-au/resource-cop/issues/70) and preserve prior observations. Start approved jobs as soon as capacity permits. A short idle baseline helps compare overhead. Elapsed idle time cannot qualify a busy worker or hold up a build. Long observations remain optional.

Confirm verified SSH identity, approval and the worker setup. Keep provisioning and service changes in the infrastructure pipeline. Preserve active collectors and protections. Label busy samples separately in any overlapping study.

Use a reviewed revision, pinned toolchain, locked dependencies and isolated output directories. Give cooperating jobs the same absolute lock path and a single writer for each worktree. Check memory and disk before admission. Limit test threads separately from Cargo build parallelism.

## Qualify a real build cycle

For [Resource Cop #64](https://github.com/ndx-au/resource-cop/issues/64), collect the following evidence together.

1. Sample baseline CPU, RSS plus swap, pressure and the worker cgroup's cumulative write bytes. Record daemon identity and active protections.
2. From an empty target directory, run `ndu-build build`, then `ndu-build test` twice using the same target. Require successful compilation, passing tests and a warm repeat. Keep timestamps, versions, status and logs for each job.
3. During compilation, submit `ndu-build check` from a separate checkout sharing the worker lock. Verify busy status and exit 75 without a second compile.
4. Match Resource Cop's write deltas for that cgroup to the kernel counter change from baseline. Keep the cgroup and collector alive through deferred writeback. Capture a fresh frame after writes settle and verify recovery against the provider's memory and overhead budgets. Reject missing attribution, stale or dropped samples, unexplained byte discrepancies, daemon restarts or changed protections. Retain incomplete runs for diagnosis.

## Capture field activity

For [Resource Cop #65](https://github.com/ndx-au/resource-cop/issues/65), pair normal quiet periods with recurring activity on an opted-in host. Align process or service CPU, I/O, pressure and recovery with the symptom. Add temperatures or fan readings when available. Note competing explanations and observer overhead. Keep field observations independent of compile results. An uneventful window supplies baseline data only.

## Observe other tools during the same jobs

| Observer | During the job | Evidence boundary |
| --- | --- | --- |
| Resource Cop | Read passive pressure and sample age alongside OS CPU, memory and I/O counters. Check recovery after completion. | Preserve leases and incident recording. Never count this as idle evidence. |
| Ops Mon | Observe the same intervals, noting stale samples, missed updates and UI responsiveness. | Record SSH and mesh separately. No discovery without opt-in. |
| Ops Man | Compare read-only pressure and freshness with the source. Verify local inspection remains usable. | Require pinned live meshd and both providers for [#95](https://github.com/ndx-au/resource-cop/issues/95). A fixture pass cannot close it. |
| Sleepi | If an approved instance already exists, observe passive status and lifecycle events only. | No wake, stop, cancellation, upgrade or synthetic traffic. Defer candidate comparisons until the port is ready. |

Record absent or unsupported tools as unavailable. Abort optional observations if they interfere with the job, protections or another trial. Never repeat a costly build solely to fill an evidence gap. Compare matched normal jobs before proposing sccache or additional workers.

## Evidence handoff

Keep a sanitized row per job with timestamps, job ID, versions, cache state, peak resource counters, pressure transitions, sample gaps, recovery time and deviations. Remove host identifiers, paths, private project names and raw diagnostics before sharing. Review separately against each issue's acceptance criteria. No automatic closures, release promotion or visibility changes.
