---
name: ndu-ops-man
description: Inspect NDU service and provider health, local or configured remote Ops Man views, and versioned incident or history data.
---

# Ops Man

## Passive first read

Check installed help for `--agent` and establish scope before collecting. Prefer `ops-man --agent` when supported. Use ops-man status --host ALIAS --agent for an approved target. Check source timestamps separately from event history. A working history reader cannot prove current service health.

Keep each --host argument in verification commands. Remote clock uncertainty prevents ordering events across hosts by timestamp alone.

Use the existing read-only routes below on older releases. A failed probe is evidence, not a reason to retry blindly. Default deadlines are 3 seconds locally and 5 seconds for SSH. Explain any longer wait before using `--probe-timeout-ms`. Read partial results (3) and unavailable results (4) for gaps. Stop on refusal (77).

Report current facts with source and age, observed zeroes, gaps, then the most useful scoped verification command. Exclude stale facts from current health. Check the argument list and capability before suggesting a next action. Never execute a mutating suggestion without explicit authorization.


Use this operator console for service/provider context, alongside host-level sampling when available. A standalone Ops Man binary can be used with whichever local providers are installed.

```sh
ops-man doctor --json
ops-man status --json
ops-man services --json
```

Read provider health, supported operations and timestamps. Exit 3 can mean partial data. An unavailable or stale provider is unknown coverage, not an empty healthy result. Resource Cop `history-v1` can be available on older installations even without the `rcop snapshot` command. Do not compensate by querying mutable Resource Cop live status. Sleepi without configuration provides no service evidence.

For a named configured host, use `ops-man status --host ALIAS --json` or `ops-man services --host ALIAS --json`. Verify local help and that the alias is approved. Remote operation requires Ops Man available on the remote host. A missing binary, unsupported action, bad SSH alias and command deadline deserve distinct explanations. Never replay fixtures as current live observations.

Use the current `ops-man --help` for history options. Use `ops-man tui` for an interactive view when requested. Versions advertising `--standalone` may read a permitted running mesh broker for interactive fleet observation. For local-only viewing use `ops-man tui --standalone`. Keep fixture and replay sessions isolated. Status and diagnosis use read-only operations. A confirmed service action must have an explicit requested local service and operation. Use the installed action contract and its identity checks, report a stale selection refusal, and never retry against a different daemon or wait automatically.
