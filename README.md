# NDU · NDX Developer Utilities

**[Alpha.8](https://github.com/ndx-au/ndu/releases/tag/v0.1.0-alpha.8)** · [Diagnose compilation pressure](docs/pressure-console.md) with `ndu --agent`. In either viewer press **h** to toggle guidance and **p** to toggle anomaly pinning. Check installed help before using these options on older releases.


Find out why a workstation is slowing down, decide where to run a build and monitor a fleet from a terminal or coding agent.

- [Resource Cop](resource-cop/) records pressure incidents and helps pace workloads.
- [Sleepi](sleepi/) lets idle HTTP services sleep and wake on demand.
- [Ops Man](ops-man/) brings service status and incident investigation into one console.
- [Ops Mon](ops-mon/) displays local and remote telemetry in a grid or slideshow.

## What changed in alpha.8

The macOS installer now displays download progress without an awk syntax error. Existing alpha.7 installations already have the same executables.

## What changed in alpha.7

Alpha.7 opens local diagnostics in `ops-mon` and switches to a grid when another machine reports live telemetry. Press **Enter** to inspect a host, **d** for local diagnostics or **a** to resume automatic layout. In Ops Man, press **f** for the fleet.

**Network default in alpha.7.** The broker shares aggregate metrics with eligible tailnet peers automatically. LAN sharing requires a separate decision for each identifiable network. Use `ops-mon --standalone` for one local session or `ndu mesh disable` to opt out persistently. Review [what gets shared](docs/meshd.md) before enabling mesh.

**Mesh connectivity.** Telemetry uses TCP 43111. LAN discovery uses multicast DNS on UDP 5353. The installer leaves firewall rules unchanged. If a peer is missing or has no readings, run `ndu mesh status` on both hosts and see [firewall and WSL 2 checks](docs/ndx-dev-utils.md#mesh-connectivity).

## Install the public alpha

Run from any directory as your normal user on Linux x86-64 (including WSL 2) or macOS on Apple Silicon and Intel. You need curl, a POSIX shell and a SHA-256 utility. No GitHub login, Python, compiler or root access is required.

```sh
curl -fsSL https://raw.githubusercontent.com/ndx-au/ndu/main/install.sh | sh
```

Linux ARM64 users can install alpha.6 by appending `-s -- --version v0.1.0-alpha.6` after `sh`. Alpha.8 does not include a Linux ARM64 build.

The bootstrap verifies the native installer. The installer checks the signed release manifest and executable hashes before activation. To inspect the script first, read [install.sh](https://github.com/ndx-au/ndu/blob/main/install.sh). For binaries only, replace `| sh` with `| sh -s -- --binaries-only`. Add `$HOME/.local/bin` to PATH if necessary.

Watch the terminal for the selected version, transfer progress, verification results and service paths. For a persistent mesh opt-out, replace `| sh` with `| sh -s -- --standalone`.

## First run and maintenance

```sh
export PATH="$HOME/.local/bin:$PATH"
ndu doctor
ndu status
ops-man tui
ops-mon
ndu check
ndu update --quiet
```

Use `ndu rollback` to restore the previous installation offline or `ndu uninstall` to remove the suite with confirmation. If you have an older private alpha, run the public bootstrap once to migrate. Running `sleepi` for the first time creates the starter configuration at `~/.sleepi/config.json` if missing and continues startup. Existing configurations are preserved.

## Monitor several hosts

Save a profile as `~/.config/ndu/hosts.json` (or under `$XDG_CONFIG_HOME/ndu`). Replace the example alias with an existing trusted SSH target.

```json
{"version":1,"hosts":[{"id":"local","local":true},{"id":"worker","ssh":"worker"}]}
```

Run `ops-mon --sample-all` to collect one report. Local collection works without a profile. SSH targets need noninteractive authentication. This one-shot command does not participate in Mesh.

## Ask your agent

Run `ndu skills install` and reload your harness. Ask `$ndu why is my machine slow?` for a report based on available measurements. An illustrative result might read:

> Two hosts responded. The workstation reported sustained I/O pressure and deferred a build. The worker reported no pressure. Check recent incidents with `rcop incidents --history --last 10 --json` before starting another local build.

See [installation and service setup](https://github.com/ndx-au/ndu/blob/main/docs/ndx-dev-utils.md) and the [operator wiki](https://github.com/ndx-au/ndu/wiki). This is alpha software. Back up configuration before changing service settings. Live macOS and WSL qualification is ongoing.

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

## Project

[Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changes](CHANGELOG.md) · [MIT license](LICENSE)
