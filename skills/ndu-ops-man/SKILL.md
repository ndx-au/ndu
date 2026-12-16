---
name: ndu-ops-man
description: Inspect NDU service and provider health, local or configured remote Ops Man views, and versioned incident or history data.
---

# Ops Man

Use this operator console for service/provider context, alongside host-level sampling when available. A standalone Ops Man binary can be used with whichever local providers are installed.

```sh
ops-man doctor --json
ops-man status --json
ops-man services --json
```

Read provider health, supported operations and timestamps. Exit 3 can mean partial data. An unavailable or stale provider is unknown coverage, not an empty healthy result. Resource Cop `history-v1` can be available on older installations even without the `rcop snapshot` command. Do not compensate by querying mutable Resource Cop live status. Sleepi without configuration provides no service evidence.

For a named configured host, use `ops-man status --host ALIAS --json` or `ops-man services --host ALIAS --json`. Verify local help and that the alias is approved. Remote operation requires Ops Man available on the remote host. A missing binary, unsupported action, bad SSH alias and command deadline deserve distinct explanations. Never replay fixtures as current live observations.

Use the current `ops-man --help` for history options. Use `ops-man tui` for an interactive view when requested. Versions advertising `--standalone` acquire the mesh broker automatically for interactive fleet observation. For local-only viewing use `ops-man tui --standalone`. Keep fixture and replay sessions isolated. Status and diagnosis use read-only operations. A confirmed service action must have an explicit requested local service and operation. Use the installed action contract and its identity checks, report a stale selection refusal, and never retry against a different daemon or wait automatically.
