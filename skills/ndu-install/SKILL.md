---
name: ndu-install
description: Install or update NDU, manage opted-in agent skills, diagnose installer access and capabilities, or use supported rollback and removal.
---

# NDU installer

## Passive first read

Check installed help for `--agent` and establish scope before collecting. Prefer `ndx-dev-utils --agent` when supported. Review bundled tools and installation coverage. Verify PATH separately. Missing siblings do not justify an unsolicited repair.

Bundled binaries establish file presence only. Check installed help per provider before relying on a newer operation in a mixed installation.

Use the existing read-only routes below on older releases. A failed probe is evidence, not a reason to retry blindly. Default deadlines are 3 seconds locally and 5 seconds for SSH. Explain any longer wait before using `--probe-timeout-ms`. Read partial results (3) and unavailable results (4) for gaps. Stop on refusal (77).

Report current facts with source and age, observed zeroes, gaps, then the most useful scoped verification command. Exclude stale facts from current health. Check the argument list and capability before suggesting a next action. Never execute a mutating suggestion without explicit authorization.


Start with `command -v ndx-dev-utils`, then check the user-local executable and its `--help`. Verify which target and release are in scope. A tool with an unsupported command, a PATH problem and a broken installation need different fixes. The public suite requires no GitHub login. Do not change credentials, enable services, add skill directories or reinstall while diagnosing unless requested.

Use the [current installer guide](https://github.com/ndx-au/ndu/blob/main/docs/ndx-dev-utils.md) for public bootstrap commands and checksums. Choose the signed release or explicit candidate authorized by the operator, preserve existing settings and prior activation, and verify the installed binaries. Use `--binaries-only` for a binaries-only request or disposable verification. Service changes need explicit operator scope. Do not substitute an unpinned bootstrap when validation fails.

When the installed version advertises these options, opt in with `ndx-dev-utils --install-skills`. Target a specific detected harness with `--skill-harness` and repeat it for multiple destinations. Review the detected directories for the current user. Use `--list-skills` to inspect managed copies, `--update-skills` to refresh and `--remove-skills` to remove verified managed files. Preserve unowned or operator-modified files and report their paths. Earlier suite releases may lack skill management. Standalone operator skills can still be obtained from the canonical project sources. Keep standalone Resource Cop's compatible `rcop skill install` command for that skill only.

An upgrade can require the new bootstrap to pick the consolidated bundle. Use documented `ndx-dev-utils --rollback` and `-rm` only when asked to restore or remove an installation. Respect destructive confirmation and use `--no-services` when services should remain untouched. Verify activation, command capabilities and ownership after the change.

For a requested public installation use `curl -fsSL https://raw.githubusercontent.com/ndx-au/ndu/main/install.sh | sh`. For an existing installation use `ndu doctor`, `ndu check` and, when approved, `ndu update`. Never request GitHub credentials for these steps.

On versions with automatic mesh, explain that normal installation can publish aggregate readings to eligible tailnet peers and that LAN sharing is a separate per-network choice. The installer option `--standalone` persists a user opt-out. The viewer option affects only that invocation. Use `ndu mesh status --json` and `ndu mesh peers --json` to distinguish user policy, broker ownership, routes and fresh observations. Preserve separately managed services.

Explain the firewall advisory when relevant. LAN discovery uses UDP 5353 multicast and telemetry uses TCP 43111 on the reporting host. Check for a pending macOS application prompt or a Linux inbound policy decision. On WSL 2, check the guest network mode and distinguish host from guest reachability. Never change firewall rules as part of installation.
