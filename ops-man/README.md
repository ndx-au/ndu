# Ops Man

**Operations manager for the software factory floor.**

A build is waiting for capacity. A service is waking up. The host looks busy. Ops Man brings those observations into one terminal so you can decide whether to wait, investigate or intervene.

**Status — in development.** This repository contains the [product requirements](PRD.md) and [delivery roadmap](ROADMAP.md). Operator guides and troubleshooting live on the [Ops Man wiki](https://github.com/ndx-au/ops-man/wiki) (owned by Neon). You can install a development build from source or try the offline demo without running providers. [M0 qualification](https://github.com/ndx-au/ops-man/issues/24) and [public-beta sign-off](https://github.com/ndx-au/ops-man/issues/65) remain open.

## NDX developer utilities · alpha

The macOS alpha is read-only. Service controls require Linux.

Signed in to GitHub CLI as an active **ndx-au** member? Install all four tools from any directory on Linux, WSL 2 or macOS.

```sh
curl -fsSL https://ndx.au/ndx-dev-utils | sh
```

For development use the [NDU GitHub source](https://github.com/ndx-au/ndu#development). The website tracks published releases.

If the website endpoint is unavailable, use the identical release copy.

```sh
curl -fsSL https://github.com/ndx-au/sleepi/releases/download/v0.1.0-alpha.3/ndx-dev-utils.sh | sh
```

[ndx-dev-utils](https://github.com/ndx-au/ndu/blob/main/docs/ndx-dev-utils.md) checks membership and repository access before installing into `~/.local/bin`. Requires Python 3.11+ with venv and pip or uv. Resource Cop starts in observation mode. Review Sleepi's boot policies first because it can start or stop configured workloads. For binaries only, end the command with `| sh -s -- --no-services` instead of `| sh`.

Existing commands? Answer `y` to back them up and replace them. Press Enter to cancel. To approve replacement in advance, use `curl -fsSL https://ndx.au/ndx-dev-utils | sh -s -- --replace`.

Run `~/.local/bin/ndx-dev-utils --quiet` to refresh silently. Run `~/.local/bin/ndx-dev-utils -rm` to uninstall with confirmation. The standalone instructions below remain available.

## One host, two independent tools

| Operator question | Source |
| --- | --- |
| Can another build fit? Which workloads are competing for resources? | [Resource Cop](https://github.com/ndx-au/resource-cop) |
| Why is a service asleep? Is a wake request waiting or already starting? | [Sleepi](https://github.com/ndx-au/sleepi) |
| What changed around the time the host slowed down? | Ops Man aligns available observations and links back to their sources. |

Ops Man starts **read-only**. Either provider can run alone. The pinned Resource Cop client supplies historical evidence. Current build admission is unavailable. A missing budget never grants permission to build.

See a [terminal capture at 80×24](docs/terminal/overview-80x24.txt) or [120×40](docs/terminal/overview-120x40.txt). Both use fictional inputs.

## Install and inspect one host

For operator testing, download the [x86-64 Linux candidate at 7d766ab](https://github.com/ndx-au/ops-man/actions/runs/49417909475) and follow the [installation and checksum guide](docs/distribution.md). The workflow artifact expires on 14 March 2027. The source build remains available.

Use Linux and a current stable Rust toolchain. From the checkout, choose a user-owned prefix.

```sh
prefix="$HOME/.local"
cargo install --locked --path . --root "$prefix"
export PATH="$prefix/bin:$PATH"
ops-man doctor --json
ops-man tui --fixture demo
```

In an ordinary SSH session on the installed host, run `ops-man tui` for local readings, or `ops-man tui --mesh --fixture demo` for the offline mesh floor demo. Bare `ops-man` prints concise usage; unusable human invocations print usage, a valid example, and the [wiki](https://github.com/ndx-au/ops-man/wiki) to stderr with exit 2. Use **1–6** to switch views, **Enter** to inspect, **?** for help and **q** to exit. The [terminal guide](docs/terminal.md) covers the 80×24 minimum, `--ascii` / narrow-terminal [NDU branding fallbacks](docs/branding/README.md) and recovery. Explicit fixture mode shows REPLAY. No daemon or root access is required.

## First operator check

1. In the demo, compare the host pressure and build slots with the two provider health labels. Press **Enter** to inspect why `indexer` is waiting. Press **Esc**, then **r**. The selection should stay on that ID.
2. Run `ops-man tui --fixture partial --ascii --no-color`. Check that Sleepi stays usable while Resource Cop is unavailable. Press **6** for diagnostics. Quit with **q**.
3. Try `ops-man status --fixture partial --json`. Expect exit 3 and an unavailable source. Check [the example](docs/examples/partial.json) before automating decisions.
4. On a disposable development host, compare read-only views with provider records. Check counters for unexpected service activity. Keep controls off for this test.

## Optional local service controls

[Preview and confirm a Sleepi wake](docs/actions.md) with explicit opt-in. Wait cancellation requires a structured permission missing from the pinned provider.

## Agent quick start

```sh
ops-man capabilities --json
ops-man status --fixture demo --json
ops-man services --fixture demo --id indexer --json
ops-man events --fixture demo --samples 2 --json
ops-man --mesh --fixture demo --json
```

All `--json` invocations write exactly one versioned JSON object to stdout (including on handled errors) and keep human diagnostics off stdout. Use the [v1 contract and measured compatibility matrix](docs/contracts.md) and the [Ops Man wiki](https://github.com/ndx-au/ops-man/wiki). Check the exit code and each source before making a decision. Missing data stays missing. History can explain a prior stall but cannot grant admission. Resource Cop daemon queries are disabled because they can alter expired leases. Sleepi may report a queued request as starting. The providers retain their own policies and interfaces.

## Incident review

Try `ops-man tui --fixture incident` and press **5**. Search for `request-42` with **/** to inspect linked records across providers. The [incident guide](docs/incidents.md) explains how to export selected events and replay them offline.

## Optional read-only SSH targets

Run `ops-man services --host east --json` for a configured alias, or `ops-man tui --host east --host west` and use **[** and **]** to switch targets. Read the [requirements and troubleshooting guide](docs/remote.md) before use. The remote command must already be installed.

## Development

Build on Linux with stable Rust and Cargo (edition 2024). Run `cargo build --locked` and `cargo run --locked -- --help`. Before submitting changes, run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked`.

Start with the [agent workflow](AGENTS.md), [PRD](PRD.md) and [P00 entry gates](ROADMAP.md#p00--establish-the-command-and-provider-contracts). Record delivery evidence on the mapped GitHub issues and session history in [dotProgress](.progress/README.md).

## License and attribution

[MIT](LICENSE). The bundled dotProgress specification and optional agent integration come from [upstream revision 64c6d08](https://github.com/ndx-au/dotProgress/tree/64c6d08a2dcc81d56f218dab9b0f9c55d0227bcc). Their [MIT notice](.progress/LICENSE) covers those materials.
