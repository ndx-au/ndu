# ndu

NDX Dev Utilities — coordinating surface for NDX ops/dev utilities, including **resource-cop**, **sleepi**, **ops-man**, and **ops-mon**.

This repository follows the NDX delivery workflow: phased roadmap, issue-backed workslices, independent phase-exit verification, and append-only session history ([`dotProgress`](.progress/README.md)).

## Development

Use the installer source from GitHub. While NDU is private, GitHub CLI supplies authentication. Run as a normal user with GitHub CLI and a supported Linux, WSL 2 or macOS target.

```sh
gh api --hostname github.com -H 'Accept: application/vnd.github.raw+json' 'repos/ndx-au/ndu/contents/install.sh?ref=main' | sh
```

The installer checks active ndx-au membership and verifies GitHub’s SHA-256 digest for each downloaded executable. Pass `--no-services` with `sh -s -- --no-services` to install binaries alone. On supported systems the default installer and Sleepi are both native Rust executables. The optional Python installer fallback requires Python 3.11+ but also installs the same Rust Sleepi executable. No Sleepi wheel, virtual environment or pip dependency is needed.

An upgrade keeps the preceding suite files for `ndx-dev-utils --rollback`. Sleepi’s configuration and application state remain in their existing locations. Review Sleepi’s native migration and rollback notes before restarting a configured service.

## Distribution

[Released installer](docs/ndx-dev-utils.md) · [Suite manuals](docs/operator-manuals.md) · [Product requirements](PRD.md) · [Suite contract](protocol/README.md) · [Neon wiki assignment](docs/neon.md) · [Agent handoff](docs/full-auto.md)
[Remote Rust builds in NDU candidates](docs/build-client.md)

The website publishes a reviewed copy of `install.sh` at release time. Alpha.3 remains available from the original publishers. NDU now owns future installer work. The native Rust installer and mesh daemon ship from this repository. Applications keep working independently.

## Developing the workspace

The NDU installer and meshd share this Rust workspace with [Sleepi](sleepi/), [Resource Cop](resource-cop/), [Ops Man](ops-man/) and [Ops Mon](ops-mon/). Install the toolchain pinned in `rust-toolchain.toml`. From the repository root, use `cargo test --workspace --locked` for the full suite or `cargo test --locked -p ops-mon` for a specific package. Linux builds of the Resource Cop tray require the native packages listed in its CI workflow. NDU Build remains independently installable from its own repository.

Use each product's `map:<path>` selector for planning and delivery. Source pins, historical issue boundaries and rollback are recorded in the [workspace import record](docs/native-workspace-import.md).

## Agent skills

Use `$ndu` to report local and configured host health, compare machines, monitor for a bounded period, or diagnose fan, network, service or build pressure. It uses `ops-mon --sample-all` where supported. The default profile is `${XDG_CONFIG_HOME:-$HOME/.config}/ndu/hosts.json`. An absent profile limits the report to the local host. Select a different profile with `--config FILE`, or ask for local-only coverage.

| Skill | Use |
| --- | --- |
| [ndu](skills/ndu/SKILL.md) | Fleet health, monitoring, comparisons and diagnostics |
| [ndu-rcop](skills/ndu-rcop/SKILL.md) | Resource Cop diagnostics and build guardrails |
| [ndu-sleepi](skills/ndu-sleepi/SKILL.md) | Sleepi status, configuration and operator requests |
| [ndu-ops-man](skills/ndu-ops-man/SKILL.md) | Ops Man local or configured remote service and provider inspection |
| [ndu-ops-mon](skills/ndu-ops-mon/SKILL.md) | Ops Mon profiles, samples and dashboard |
| [ndu-build](skills/ndu-build/SKILL.md) | Rust jobs on an approved SSH worker |
| [ndu-install](skills/ndu-install/SKILL.md) | Installer lifecycle and managed skills |

The checkout exposes the same skills under `.agents/skills` and `.claude/skills`. For use outside the checkout, opt in on a build that supports `ndx-dev-utils --install-skills`. Use `--skill-harness` to select supported harnesses or let the installer detect existing harness directories. Use `--list-skills`, `--update-skills` and `--remove-skills` to manage installed copies. The installer preserves unowned or modified files. The compatible standalone `rcop skill install` command installs `ndu-rcop`.

[Agent skills and fleet operations](https://github.com/ndx-au/ndu/wiki/Agent-Skills)

## Contributor entry points

| Doc | Role |
| --- | --- |
| [AGENTS.md](AGENTS.md) | Authoritative agent delivery workflow and project technical notes |
| [ROADMAP.md](ROADMAP.md) | Milestone → Phase (`P00`+) → Workslice (`Pnn-Snn`) plan |
| [.progress/README.md](.progress/README.md) | Append-only progress log specification |
| [.github/ISSUE_TEMPLATE/workslice.md](.github/ISSUE_TEMPLATE/workslice.md) | Workslice issue template |


## Attribution

The bundled dotProgress specification and optional agent integration come from upstream revision `64c6d08`. Its MIT notice covers those materials. [Progress specification](.progress/README.md) · [Upstream](https://github.com/ndx-au/dotProgress) · [License](.progress/LICENSE)
