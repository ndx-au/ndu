---
name: ndu
description: Observe a local host and configured fleet, compare host health, monitor for a bounded period, or diagnose CPU, fan, memory, network, service and build pressure with the NDU tools.
---

# NDU fleet operations

## Passive first read

Check installed help for `--agent` and establish scope before collecting. Prefer `ndu --agent` when supported. Use this single call for the default fleet and local providers. For a custom profile use ops-mon --sample-all --config FILE --agent. For local requests use ops-mon --agent, then only relevant local providers. Never issue an unrestricted fleet read for a subset. Treat process group RSS and simultaneous PSI as overlap, not proof of cause.

For fleet responses, pair each host's sample values with the ordered `facts["ops-mon"].columns` names. A null sample has no current evidence. Keep numeric zeroes. Scope local groups and provider reports to this machine even when a remote host is named local. If a remote is under pressure, check its approved SSH alias with a scoped Ops Man read before recommending action.

If an older Ops Mon rejects the group probe, keep the fleet readings. Mark local process attribution unavailable. Replay the provider argv only after checking scope.

Use the existing read-only routes below on older releases. A failed probe is evidence, not a reason to retry blindly. Default deadlines are 3 seconds locally and 5 seconds for SSH. Explain any longer wait before using `--probe-timeout-ms`. Read partial results (3) and unavailable results (4) for gaps. Stop on refusal (77).

Report current facts with source and age, observed zeroes, gaps, then the most useful scoped verification command. Exclude stale facts from current health. Check the argument list and capability before suggesting a next action. Never execute a mutating suggestion without explicit authorization.


1. Establish scope. By default include the local host and the SSH aliases already in the NDU host profile. Use only local readings when asked for local only. Use the named profile when specified. Do not invent hosts or start mesh discovery during routine diagnosis.
2. Resolve tools with `command -v`. If missing, check for executables in `$HOME/.local/bin` and use their absolute path or a command-local PATH. Check relevant help output before using a flag from a different version. Missing tools and unsupported flags are separate from collection or configuration errors. Offer the documented installer or repair only when needed and authorized.
3. Run `ops-mon --sample-all` for the fleet, or pass `--config FILE` for another profile. This includes one local result even when a profile lists only remote hosts. If the default profile is absent, report local-only coverage. For local-only requests use `ops-mon --sample` if supported. Treat partial results as usable evidence and report each failed host.
4. Start with a compact fleet overview. For hosts needing attention add fresh readings, useful service evidence and a short coverage note. Omit unknown, stale and empty readings from the metrics, retain measured zeroes, and report stale or unavailable sources separately. Keep the data source and time range clear. End with useful copyable shell commands and evidence-based recommendations in priority order.
5. Add service context only as needed. Use `ops-man status --json` locally or `ops-man status --host ALIAS --json` for an already configured alias, if the remote Ops Man supports it. `ops-man doctor --json` helps explain provider availability. On the same host `rcop snapshot --json` and `rcop services --json` are passive where supported, and `sleepi status` reads existing state. An older Resource Cop can expose offline Linux history. Never substitute `rcop status` or `rcop budget` for a passive snapshot. A missing Sleepi configuration is a coverage gap, never evidence of healthy running services.
6. For comparison, bounded monitoring, host-profile configuration and fan, network or build triage, read [fleet workflows](references/fleet-workflows.md). Monitoring and diagnostics collect observations. Apply changes only when the request authorizes the specific action, use the narrowest change, then check the same signal again. Leave mesh, service starts, stops, configuration changes, installs and cleanup outside passive runs.

Specialist skills cover narrower tasks when installed. Their names are `ndu-ops-mon`, `ndu-ops-man`, `ndu-rcop`, `ndu-sleepi`, `ndu-build` and `ndu-install`. This skill can collect and explain the core evidence without requiring all specialists.

Use the [report template](references/report.md) whenever presenting a diagnostic result. For a named target or subset, restrict collection before connecting. Use a matching profile or targeted Ops Man reads. Never poll other hosts simply to filter the output later. With no usable NDU tools, explain which commands were inaccessible and offer installation or PATH repair before attempting any change.

For a requested mesh diagnosis on supported releases, read `ndu mesh status --json` and `ndu mesh peers --json` on approved hosts. Report the selected transport and fresh provider readings separately from discovery. A timeout alone cannot establish firewall filtering. Under WSL 2, distinguish guest NAT from Windows connectivity. Leave sharing and firewall policy unchanged during diagnosis.
