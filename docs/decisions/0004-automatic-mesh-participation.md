# 0004 · Automatic mesh participation

**Status.** Adopted for M7. This supersedes the default participation policy in [0003](0003-optional-meshd-package.md) when M7 is qualified. The installed alpha.6 policy remains documented there.

## Discovery and access

Plain viewer commands start or reuse mesh and show the local host immediately. Automatic tailnet participation publishes and receives the allowlisted read-only host summary only over validated tailnet routes and within the tailnet's access policy. Local monitoring remains available when Tailscale is absent, stopped or inaccessible. A route can be discovered before it is validated and reporting.

LAN discovery and publication require a separate interactive decision for each network. Remember both approval and refusal for the identified network. A network change requires a new decision and stops use of the old LAN scope. If the network cannot be reliably identified, consent cannot be reused. Noninteractive use leaves unknown LANs disabled. Tailnet state does not imply LAN permission. Revoking consent stops activity for that scope.

## Process ownership and controls

On native Linux and macOS with a usable user service manager, prefer a managed persistent broker. Otherwise use a shared ephemeral broker and release it after its last owning viewer leaves. Discover and reuse existing compatible brokers. Viewer exit cannot stop a persistent broker or resources owned by another user or installer. Older profiles and foreign or edited units retain their ownership. Keep migration, rollback, and service repair observable and reversible.

A viewer's `--standalone` flag skips all mesh activity for that invocation. Suite-wide `ndu mesh` controls expose effective policy, scope, reason, persistence and peer state, and allow disabling participation and changing LAN decisions. An explicit administrative or user disable takes precedence over automatic startup, including in restored sessions and after upgrade.

## Data boundary

Expose only versioned, allowlisted aggregate observations and the scoped peer identity required to distinguish hosts. Keep raw hostnames, IP addresses, usernames, paths, process details, service identities, incident payloads, configuration, credentials and control operations out of the shared summary. The existing mesh size, capability, validation, freshness and latest-only rules still apply. A discovered, unavailable, stale or warming provider must remain distinguishable from one that reports a measured zero. New metrics need explicit projection and review before publication.

## Qualification

Exercise local-only, approved and refused LAN, LAN change, validated and unavailable tailnet, disabled and standalone modes through public commands. Verify both directions with two approved clean installations and a real changing workload, compare against independent host observations and test loss, recovery and withdrawal. Review payloads with known-bad data that the projection must remove, and count workers, sockets and wire traffic after shutdown or opt-out. Native persistence and no-manager fallback require platform evidence. Historical releases retain their documented policy.
