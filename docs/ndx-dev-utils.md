# ndx-dev-utils

[Suite manuals and release links](operator-manuals.md)

One user install for Resource Cop, Sleepi, Ops Man and Ops Mon. The installer and its [source](../scripts/ndx-dev-utils) live in NDU. The published alpha.3 bootstrap still fetches its pinned copy from Ops Man. Each project publishes its own GitHub Release assets. The terminal banner adapts the [NDX logo](https://ndx.au/NDX-logo-white.svg).

## Before installing

Use an ordinary user account with GitHub CLI access to all four ndx-au repositories. Run `gh auth login --hostname github.com` if necessary. Install Python 3.11+ with venv and pip or use Python 3.11+ with uv. Sleepi dependencies come from your configured Python package index.

Review `~/.sleepi/config.json` before installing. Starting Sleepi applies its boot policies and may start or stop configured workloads. Add `--no-services` to **each** install or refresh command for binaries only.

Run from any directory with an active ndx-au membership.

```sh
curl -fsSL https://ndx.au/ndx-dev-utils | sh
```

If the website endpoint is unavailable, use the identical release copy.

```sh
curl -fsSL https://github.com/ndx-au/sleepi/releases/download/v0.1.0-alpha.3/ndx-dev-utils.sh | sh
```

The public [bootstrap](https://github.com/ndx-au/sleepi/releases/tag/v0.1.0-alpha.3) checks GitHub login, membership and repository access, then downloads the private installer into a temporary directory, verifies its pinned SHA-256 and cleans up. The current directory stays untouched. If membership cannot be verified, check the active account and run `gh auth refresh -h github.com -s read:org` if necessary. For binaries only, replace `| sh` with `| sh -s -- --no-services`. Add `export PATH="$HOME/.local/bin:$PATH"` to your shell profile if needed.

## What gets installed

For the current native alpha, use the GitHub bootstrap in the repository README. The installer checks release visibility for each project, selects compatible native executables by host and records each component’s actual tag and SHA-256. Sleepi alpha.4 is a Rust binary on Linux and macOS, including the Linux binary on WSL 2. The older website and release bootstrap links above describe the historical alpha.3 release.

### Release publishers and v0.1.0-alpha.3 pins

`ndx-au/ndu` holds the installer source and is not yet the `v0.1.0-alpha.3` installer publisher (moving installer publication to NDU is P01). The four tool repositories publish the `v0.1.0-alpha.3` release assets for `<host>` in `linux-x86_64`, `linux-aarch64`, `darwin-x86_64`, and `darwin-aarch64`:

- `ndx-au/resource-cop`: `rcop-<host>`, `resource-copd-<host>`, `resource-cop-ui-<host>`, and `resource-cop-tray-<host>`.
- `ndx-au/sleepi`: one `sleepi-*-py3-none-any.whl` and the historical bootstrap asset `ndx-dev-utils.sh` on tag `v0.1.0-alpha.3`.
- `ndx-au/ops-mon`: `ops-mon-<host>`.
- `ndx-au/ops-man`: `ops-man-<host>` and the private installer asset `ndx-dev-utils` on tag `v0.1.0-alpha.3` (SHA-256 `f46cc7855689996a322039de7cca695aaca3be40548df81afce0000012e98c60`).

The commands in `~/.local/bin` use a shared `current` link under `~/.local/share/ndx-dev-utils`. Updates switch that link after staging succeeds. Previous versions remain until uninstall. For unmanaged files or links, answer `y` to back up and replace them, or press Enter to cancel. Quiet or noninteractive installs require explicit approval with `--replace`. For the web installer use `curl -fsSL https://ndx.au/ndx-dev-utils | sh -s -- --replace`. Backups stay in a hidden directory under `~/.local/bin` until removal.

| Command | Purpose |
| --- | --- |
| `rcop` or `resource-cop` | Resource Cop CLI |
| `resource-copd`, `resource-cop-ui`, `resource-cop-tray` | Observation daemon and optional desktop tools |
| `sleepi` | Service proxy, dashboard and CLI |
| `ops-man tui --fixture demo` | Explore the operations console offline |
| `ops-mon` | View local host telemetry |
| `ndx-dev-utils` | Refresh or remove the suite |

## Services

After activation the installer sets up user systemd units on Linux and WSL 2 or LaunchAgents in a macOS GUI login. No root access is required. Resource Cop runs with `--disable-governor`. Sleepi requires a valid, nonempty [configuration](https://github.com/ndx-au/sleepi/blob/main/docs/configuration.md). If absent, create it and rerun the installer when ready. No demo service is started. Dashboards, UI and tray run on demand.

The Linux units are `ndx-resource-copd.service` and `ndx-sleepi.service`. On macOS look for `au.ndx.dev-utils.resource-copd` and `au.ndx.dev-utils.sleepi`. The installer skips existing unmanaged definitions and checks for running daemons. Run from a logged-in user session. Without a user manager, start `resource-copd --disable-governor` and configured `sleepi` manually. Service setup errors leave the installed binaries in place. Correct the reported problem and rerun.

## Refresh and remove

```sh
ndx-dev-utils           # report actions and service setup
ndx-dev-utils --quiet   # silent on success, errors on stderr
ndx-dev-utils --force   # reinstall the current build
ndx-dev-utils -rm       # prompt before uninstalling, even with --quiet
```

Refresh includes the installer itself. A version change or forced reinstall can restart managed daemons. Avoid refreshing during uninterrupted observation trials. No background updater is scheduled. Removal works offline, stops managed services, restores saved commands where possible and keeps app configuration and history. Review any locally edited service definitions before removal.

## Alpha coverage

Native builds target x86_64 and Arm64. Use a glibc Linux environment such as Ubuntu 22.04 on Intel/AMD or 24.04 on Arm, including inside WSL 2. Install a recent Python separately when needed. Desktop tools need a graphical session. The macOS builds use macOS 15 runners and have no Apple notarization. Ops Man controls require Linux. Ops Mon omits local network and PSI metrics on macOS and collects remote telemetry from Linux. Live macOS service operation, WSL 2 and production readiness remain to be qualified.

## Optional agent skills

The native installer ships seven skills covering the suite installer,
Resource Cop, Sleepi, Ops Man, Ops Mon and the remote build worker. Skill
installation runs independently of binary and daemon setup and needs no
Python or network connection.

```sh
ndx-dev-utils --list-skills
ndx-dev-utils --install-skills
ndx-dev-utils --install-skills --skill-harness codex --skill-harness claude
ndx-dev-utils --update-skills
ndx-dev-utils --remove-skills
```

Without a selector, installation detects local harness configuration
directories. To limit changes to particular harnesses, repeat
`--skill-harness NAME`. Supported destinations are:

| Name | Home-relative skills directory |
| --- | --- |
| `agents` | `.agents/skills` |
| `codex` | `.codex/skills` |
| `claude` | `.claude/skills` |
| `opencode` | `.config/opencode/skills` |
| `agy` | `.gemini/antigravity-cli/skills` |

When two destinations resolve to the same recognized directory, the
installer operates on that directory once. Skills remain in the user's
default harness scope. Project directories, custom roots and profiles
require a manual copy from `skills/`.

Installation opts those destinations into skill refresh on subsequent
suite updates. The installer records the files it wrote and updates or
removes a managed skill only while its files match the recorded hashes.
Directories containing edits, added files or unmanaged content remain
untouched. Check `--list-skills` for the status. Removing skills ends the
opt-in. Binary rollback and uninstall handle binary state separately.
