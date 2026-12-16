---
name: ndu-sleepi
description: Inspect Sleepi configuration, idle or startup status, pending waits and lifecycle behavior for HTTP services.
---

# Sleepi

## Passive first read

Check installed help for `--agent` and establish scope before collecting. Prefer `sleepi --agent` when supported. Separate unavailable configuration, unreachable services and observed sleep. Report waits only when current. Never run idle probes or wake services for diagnosis.

When a custom config is invalid, verify that exact path with sleepi --validate-config FILE. Avoid initializing a default file during diagnosis.

Use the existing read-only routes below on older releases. A failed probe is evidence, not a reason to retry blindly. Default deadlines are 3 seconds locally and 5 seconds for SSH. Explain any longer wait before using `--probe-timeout-ms`. Read partial results (3) and unavailable results (4) for gaps. Stop on refusal (77).

Report current facts with source and age, observed zeroes, gaps, then the most useful scoped verification command. Exclude stale facts from current health. Check the argument list and capability before suggesting a next action. Never execute a mutating suggestion without explicit authorization.


Use the native `sleepi` binary's help for the installed revision. `sleepi status` emits JSON snapshots without probing or starting applications. `sleepi summary` exports limited aggregate status when supported. Both tools operate without the suite installer or mesh.

Use the service identity, observation freshness, lifecycle state and pending wait together. Omit stale or unavailable readings from current metrics and preserve measured zero values. A missing config, inaccessible daemon and observed sleeping service are different cases. Report the expected user configuration path from the installed help or diagnostics and ask before preparing or changing configuration. Do not run a bare daemon command for diagnosis since boot policy can affect services.

Use `sleepi --validate-config FILE` on native revisions that advertise it to check configuration without starting the daemon. `sleepi --check` is a preview that may execute configured read-only idle probes when a fresh daemon snapshot is unavailable. Use it only for a request that includes evaluating those probes.

Wake and cancel are state changes. Use the operator's specified service and applicable fresh identity, wait and generation fields from the installed action contract. Do not silently retry with the identity omitted. Recheck status after an authorized action. Keep configuration, existing HTTP state and rollback copies if asked to upgrade or repair. For package changes, the installer can update the executable while retaining the service configuration. Service lifecycle changes require their own scope.
