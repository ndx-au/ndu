# Observing Rust builds on the Debian worker

This is a private operator procedure for approved development workloads. The standalone [ndu-build worker](https://github.com/ndx-au/ndu-build/tree/536ace8) serializes cooperating Cargo calls on a single host. It does not provide upload, delegation or a scheduler. Keep private builds on approved private workers. Never use its public CI to process suite snapshots.

## Protect the existing trial

1. Check [Resource Cop #70](https://github.com/ndx-au/resource-cop/issues/70) and [#64](https://github.com/ndx-au/resource-cop/issues/64). Confirm actual start and end times and preserve the uninterrupted idle CPU and 24-hour memory evidence before admitting builds. An open issue alone cannot establish collector status. If the measurement is active or uncertain, wait.
2. Confirm verified SSH host identity, current operator approval and the approved worker setup. Keep provisioning, service changes and dependencies in the infrastructure pipeline. Do not install during a measurement or restart the seven-day trial. Exclude any conflicting field windows.
3. Use a reviewed source revision, pinned toolchain, locked dependencies and separate output directories on the worker. Give cooperating jobs the same absolute lock path and a single writer for each worktree. Check available memory and disk before admission. One Cargo job does not constrain test threads or linker memory. Defer when capacity is uncertain.

## Observe real work

Take a short pre-build sample, run one requested job, then sample recovery. Record UTC times, revision, tool versions, task, cold or warm cache, duration, exit status and any observer overhead. Keep raw evidence private. Distinguish busy observations from controlled tests.

| Observer | During the job | Evidence boundary |
| --- | --- | --- |
| Resource Cop | Read passive pressure and sample age alongside OS CPU, memory and I/O counters. Check recovery after completion. | Preserve leases and incident recording. Never count this as idle evidence. |
| Ops Mon | Observe the same intervals, noting stale samples, missed updates and UI responsiveness. | Record SSH and mesh separately. No discovery without opt-in. |
| Ops Man | Compare read-only pressure and freshness with the source. Verify local inspection remains usable. | Require pinned live meshd and both providers for [#95](https://github.com/ndx-au/resource-cop/issues/95). A fixture pass cannot close it. |
| Sleepi | If an approved instance already exists, observe passive status and lifecycle events only. | No wake, stop, cancellation, upgrade or synthetic traffic. Defer candidate comparisons until the port is ready. |

Record absent or unsupported tools as unavailable. Abort optional observations if they interfere with the job, protections or another trial. Never repeat a costly build solely to fill an evidence gap. Compare matched normal jobs before proposing sccache or additional workers.

## Evidence handoff

Keep a sanitized row per job with timestamps, job ID, versions, cache state, peak resource counters, pressure transitions, sample gaps, recovery time and deviations. Remove host identifiers, paths, private project names and raw diagnostics before sharing. Review separately against each issue's acceptance criteria. No automatic closures, release promotion or visibility changes.
