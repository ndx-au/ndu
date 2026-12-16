---
name: ndu-build
description: Submit requested Rust check, test, or release builds through the pinned NDU Build SSH client to an approved worker.
---

# NDU Build

Check that `ndu build --help` advertises the client path and that `ndu-build-ssh`, `ssh`, Git and Python are available. NDU Build is independently installed, and the worker needs the matching serve contract and toolchain. The `--worker` SSH alias overrides `NDU_BUILD_WORKER`. An approved alias is required. Keep strict host verification and authentication in place. If the operator asks only about build availability, report setup or queue state without submitting a job.

Run in the requested Git checkout. Select the appropriate action from `ndu build check`, `ndu build test` or `ndu build release`. Example for an operator-approved alias named `builder`:

```sh
ndu build test --worker builder
```

The worker compiles trusted project code. Review tracked working-copy changes before submission. Use `--include` only for specific reviewed new, nonignored files, and keep credentials and private data out of the input. For a requested release artifact, use a new output destination with `--artifact` and `--output`. A standalone NDU Build installation can use the verified `ndu-build-ssh` client directly. Consult its help for the installed command form.

Treat stdout as a structured result and stderr as build diagnostics. Exit 75 means the slot is occupied. Report this and retry only within the requested deadline or policy. Exit 124 means the job timed out. Diagnose the build or the worker budget before any retry. Do not switch to a heavy local build or deploy a worker because a remote request failed. Use the [pinned build client guide](https://github.com/ndx-au/ndu/blob/main/docs/build-client.md) when preparing an authorized client.
