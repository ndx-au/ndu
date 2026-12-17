---
name: ndu-build
description: Submit requested Rust check, test, or release builds through the pinned NDU Build SSH client to an approved worker.
---

# NDU Build

## Passive first read

Check installed help for `--agent` and establish scope before collecting. Prefer `ndu build --agent` when supported. Inspect a configured alias only. A configured alias and an installed client do not establish spare capacity. Treat unknown readiness as a gap and never submit a test job as a probe.

A null ready field leaves worker readiness unknown even with a configured alias and local client. Report the gap and avoid a test submission.

Use the existing read-only routes below on older releases. A failed probe is evidence, not a reason to retry blindly. Default deadlines are 3 seconds locally and 5 seconds for SSH. Explain any longer wait before using `--probe-timeout-ms`. Read partial results (3) and unavailable results (4) for gaps. Stop on refusal (77).

Report current facts with source and age, observed zeroes, gaps, then the most useful scoped verification command. Exclude stale facts from current health. Check the argument list and capability before suggesting a next action. Never execute a mutating suggestion without explicit authorization.


Check that `ndu build --help` advertises the client path and that `ndu-build-ssh`, `ssh`, Git and Python are available. NDU Build is independently installed, and the worker needs the matching serve contract and toolchain. The `--worker` SSH alias overrides `NDU_BUILD_WORKER`. An approved alias is required. Keep strict host verification and authentication in place. If the operator asks only about build availability, report setup or queue state without submitting a job.

Run in the requested Git checkout. Select the appropriate action from `ndu build check`, `ndu build test` or `ndu build release`. Example for an operator-approved alias named `builder`:

```sh
ndu build test --worker builder
```

The worker compiles trusted project code. Review tracked working-copy changes before submission. Use `--include` only for specific reviewed new, nonignored files, and keep credentials and private data out of the input. For a requested release artifact, use a new output destination with `--artifact` and `--output`. A standalone NDU Build installation can use the verified `ndu-build-ssh` client directly. Consult its help for the installed command form.

Treat stdout as a structured result and stderr as build diagnostics. Exit 75 means the slot is occupied. Report this and retry only within the requested deadline or policy. Exit 124 means the job timed out. Diagnose the build or the worker budget before any retry. Do not switch to a heavy local build or deploy a worker because a remote request failed. Use the [pinned build client guide](https://github.com/ndx-au/ndu/blob/main/docs/build-client.md) when preparing an authorized client.
