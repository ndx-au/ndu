---
name: ndu-rcop
description: Inspect Resource Cop pressure, service restart observations and incidents, or preflight and run an explicitly requested resource-guarded build.
---

# Resource Cop

Use the standalone `rcop` CLI where available. Check the installed subcommand help and schema rather than assuming support from another release.

## Read-only diagnostics

```sh
rcop snapshot --json
rcop services --json
rcop incidents --history --last 10 --json # Linux only
```

The snapshot and configured service observation commands are passive. Older binaries may lack them. If the installed help supports Linux history, its offline records are an alternative source with their own timestamp. Check age, boot/session and journal coverage. Report a missing or truncated source separately from real zero pressure or no incidents. Keep unit and process identifiers private unless needed by the operator. A successful old history read does not demonstrate live monitoring.

Avoid `rcop status`, `rcop budget` and lease operations during passive observation because their supported contracts may maintain admission state. Do not change daemon configuration, clean storage, freeze, thaw or run a workload to obtain measurements. Use supported read-only system observations to fill specific gaps when they help.

## Requested work

For an authorized build, run `rcop budget --kind build --json` if the installed provider supports this workload, and honor denial or deferral. If destination-aware admission matters, supply the actual expected bytes, destination and required mount based on installed help. Keep the verified build mount requirement. For lease or run workflows consult `rcop lease --help` and `rcop run --help`. A guarded local build can use `rcop run --profile rust-build --wait-lease -- cargo test` when requested and supported. Do not run a second build or acquire a lease merely to diagnose contention. Resource Cop is optional when using the NDU Build remote worker.

Use the existing operator-approved fixes and normal control safeguards for any requested remediation. A process listing can contain sensitive command lines, so retain only the useful totals or identifiers. Historical standalone examples and command history are in the [Resource Cop manual](https://github.com/ndx-au/resource-cop/wiki).
