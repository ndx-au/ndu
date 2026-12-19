# NDU installation and recovery

## Install the public alpha

Run from any directory as your normal user on Linux x86-64 (including WSL 2) or macOS on Apple Silicon and Intel. You need curl, a POSIX shell and a SHA-256 utility. No GitHub login, Python, compiler or root access is required.

```sh
curl -fsSL https://raw.githubusercontent.com/ndx-au/ndu/main/install.sh | sh
```

Alpha.8 fixes the macOS progress display. Use the current script above even when installing a specific version. If a saved alpha.7 script reports an awk syntax error while downloading the catalogue, fetch the current script or run the saved copy with `sh install.sh --plain`. Plain output skips the animated progress bar and keeps checksum verification enabled.

Linux ARM64 users can install alpha.6 by appending `-s -- --version v0.1.0-alpha.6` after `sh`. Alpha.8 does not include a Linux ARM64 build.

The bootstrap verifies the native installer. The installer checks the signed release manifest and executable hashes before activation. To inspect the script first, read [install.sh](https://github.com/ndx-au/ndu/blob/main/install.sh). For binaries only, replace `| sh` with `| sh -s -- --binaries-only`. Add `$HOME/.local/bin` to PATH if necessary.

## Alpha.8 setup

In alpha.8, normal installation configures automatic participation on eligible tailnets. Interactive users can install skills and decide separately whether to share metrics on the current LAN. To opt out at installation, pass `--standalone` to the installer. A binaries-only install skips persistent service changes. See [mesh controls](meshd.md) for the participation policy.

### Mesh connectivity

Run `ndu doctor`, `ndu mesh status` and `ndu mesh peers` on both hosts. Check each direction separately. A listening broker can still be unreachable. A discovered peer may have no current measurements.

- **No LAN listener.** Confirm the broker is running and has identified the current LAN. Use `ndu mesh lan allow` only on a trusted network. Use `ndu mesh lan deny` to withdraw LAN consent. Tailnet policy is independent.
- **No LAN discovery.** Peers need multicast DNS on UDP 5353 to `224.0.0.251` on the same network. Check multicast support and wireless client isolation.
- **Peers without telemetry.** Check that the source reports fresh local samples. Telemetry readers need outbound TCP to port 43111 on the source, and the source needs corresponding inbound permission. Check the selected transport and firewall logs before attributing a timeout to filtering.
- **Linux and macOS.** On Linux, restrict any inbound permission to trusted peers on the intended interface. On macOS, check whether the application firewall is waiting for permission for the installed `meshd`. Keep firewalls enabled. The installer never changes firewall rules. Avoid public port forwarding.
- **WSL 2.** Check `wslinfo --networking-mode` when available. NAT can separate guest multicast and inbound traffic from the physical LAN. Windows connectivity alone does not establish guest reachability. Check both host and guest policy. For local viewing use `ops-mon --standalone`. For remote monitoring use a configured SSH profile when the guest is reachable over SSH.

## What the installer does

The shell reports platform and catalogue selection before downloading the native installer. The installer verifies the signed release, checks local files and reports which executables it downloads or reuses. A moving bar indicates activity when the total is unknown. It does not estimate time remaining. Redirect output for plain logs or use `ndu update --quiet` for unattended refresh.

Check the printed locations when troubleshooting. The active release is under `~/.local/share/ndx-dev-utils/current` and command links are under `~/.local/bin`. Linux user units use `${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/`. macOS user services use `~/Library/LaunchAgents/`. A skipped service is not a failed binary installation.

The interactive bootstrap reads your answers from the controlling terminal, even when piped to `sh`. It offers agent skills for detected harnesses. Normal installation configures managed mesh participation on supported systems. Quiet and binaries-only installs skip optional prompts.

- To inspect or install skills later, run `ndu skills list` or `ndu skills install`.
- On Linux with user systemd, `meshd enable` manages `ndu-meshd.service`. Check `meshd status` or run `meshd disable` to remove that opt-in. Use `ndu mesh disable` to opt out of automatic participation. See [mesh configuration](https://github.com/ndx-au/ndu/blob/main/docs/meshd.md) before sharing telemetry.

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

Run `ops-mon --sample-all` to collect one report. Local collection works without a profile. SSH targets need noninteractive authentication. The one-shot report does not start Mesh.

## Ask your agent

Run `ndu skills install` and reload your harness. Ask `$ndu why is my machine slow?` for a report based on available measurements. An illustrative result might read:

> Two hosts responded. The workstation reported sustained I/O pressure and deferred a build. The worker reported no pressure. Check recent incidents with `rcop incidents --history --last 10 --json` before starting another local build.

See [installation and service setup](https://github.com/ndx-au/ndu/blob/main/docs/ndx-dev-utils.md) and the [operator wiki](https://github.com/ndx-au/ndu/wiki). This is alpha software. Back up configuration before changing service settings. Live macOS and WSL qualification is ongoing.

## Release selection and recovery

The default channel is alpha. Only published channels can be selected. Use `ndu update --channel alpha` or `ndu install --version v0.1.0-alpha.5`. Repository access and credentials are unnecessary. A missing channel, bad signature or incomplete release should be investigated before retrying. Never bypass verification.

Existing unmanaged commands require confirmation. The noninteractive replacement option is `sh -s -- --replace` after the pipe. Keep the printed backup location. The historical `ndx-dev-utils` command and its flags remain available. For optional unattended checks schedule `ndu update --quiet` under your own account.

## Services

After activation the installer sets up user systemd units on Linux and WSL 2 or LaunchAgents in a macOS GUI login. No root access is required. Resource Cop runs with `--disable-governor`. Sleepi requires a valid, nonempty [configuration](https://github.com/ndx-au/ndu/blob/main/sleepi/docs/configuration.md). If absent, the installer skips the Sleepi user service. Running `sleepi` initializes the starter configuration automatically. A later `ndu update` can set up the service. No demo service is started. Dashboards, UI and tray run on demand.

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

Native builds target x86_64 and Arm64. The alpha.5 binaries require glibc 2.39 or later on both Linux architectures. The bootstrap compares the installed glibc version with the requirements derived from the release binaries, including on WSL 2.  Desktop tools need a graphical session. The macOS builds use macOS 15 runners and have no Apple notarization. Ops Man controls require Linux. Ops Mon omits local network and PSI metrics on macOS and collects remote telemetry from Linux. Live macOS service operation, WSL 2 and production readiness remain to be qualified.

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

### Isolate a discovery transport

For a foreground diagnostic session with no broker already running, use
`meshd run --auto --persistent --lan-only` or
`meshd run --auto --persistent --tailnet-only`. Open Ops Mon in another
terminal and check `ndu mesh status --json`. The excluded scope reports
`excluded-by-mode`. Normal LAN consent still applies. Stop the foreground
broker after testing. Use `meshd lan-scope` to diagnose an unidentified LAN.
