# NDU · NDX developer utilities

## Outcomes

One command installs a compatible set of independent tools. One optional listener shares minimal host summaries. Losing NDU, a provider or connectivity must leave local applications operational. The alpha reference is v0.1.0-alpha.3. This document defines the next increment.

| Owner | Scope |
| --- | --- |
| NDU | Installer and updater, compatibility manifest, shared visual assets, mesh protocol and fixtures, Rust meshd, integration tests, channel policy and release checks |
| Resource Cop | Local observation, incidents, leases and admission. Publishes a passive aggregate snapshot. |
| Sleepi | Lifecycle decisions, boot policies, setup, wait eligibility and passive aggregate status |
| Ops Mon | Sole host sampler, profile handling, grid and slideshow. First mesh producer and consumer. |
| Ops Man | Operational console and provider adapters. Existing confirmed local actions stay local. |

## Requirements

1. Preserve the alpha installer contract including active organization access, private temporary files, verified downloads, staged activation, isolated Sleepi dependencies, reversible backups, terminal consent, offline confirmed removal, service ownership, silent refresh and no automatic updater. Never restart a running observation trial during qualification. Explain missing configuration accurately.
2. Build shared tooling in Rust. Keep the tested Python installer until a replacement matches its behavior. Sleepi can continue to require Python. Each repo builds alone. Share versioned artifacts with fixtures and checksums. No sibling path dependencies or compulsory suite daemon.
3. Follow [mesh v1](protocol/README.md). Discovery defaults off. Running a plain command never starts mesh. Support ephemeral and explicitly persistent participation. Provide stable CLI and JSON interfaces, bounded resource use, diagnostic status and cancellation.
4. Publish immutable per-platform manifests, provenance, checksums, dependency and compatibility ranges. Keep development on GitHub. Promote the tested bootstrap to ndx.au only for releases via reviewed website changes. Keep the last known working release downloadable. Do not overwrite historical artifacts.
5. Maintain compact 24-column, standard 48-column and hero 80-column marks with ASCII fallback and Unicode variants. Measure terminal cells. Respect NO_COLOR, plain output, narrow panes and redirected streams. Keep JSON, protocol frames and quiet output clean. Show helpful usage and the relevant wiki for unusable human invocations.
6. Aim for all five repositories to be public at qualified beta. Require operator sign-off on license and history review, removal of internal examples, security and privacy findings, documented platform evidence, accessible manuals, reproducible packages, upgrades, removal and compatibility. Public builds must work without gh login, membership or private sources. Access changes and publication are deliberate release decisions.

## Evidence

Use disposable fixtures, fake clocks, real process boundaries and known-bad controls. Record the revision, environment, counts, latency, CPU, memory, network volume and remaining limits. Separate Linux, WSL 2, Intel and Apple Silicon macOS results. Distinguish simulated networks and terminals from operator trials. Never publish raw host or peer data. Preserve existing release qualifications and independently verify each phase.
