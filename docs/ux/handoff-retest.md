# P31 installer and LAN refusal retest

The pass 2 retest used revision `3b3b7068d015bbe1c7550e03b68cad1b6e78dd1c` on Debian 13.8 x86-64. The tests used private homes and runtime directories inside `unshare -Urn`. The network namespace had loopback and a veth pair, with `198.18.20.2/24` on `lan0`, a default gateway at `198.18.20.1` and a permanent gateway neighbor with MAC `02:00:00:fe:01:11`. Service managers were simulated.

## Installer handoff

`cargo test --locked --offline -j1 --test p04_package piped_bootstrap_uses_foreground_terminal_for_optional_setup -- --exact --nocapture` compiled and passed one test. The signed package fixture piped `install.sh` through a shell with a controlling terminal. Normal and `--binaries-only` installation printed all three commands.

- `~/.local/bin/ndu doctor`
- `~/.local/bin/ops-man tui --fixture demo`
- `~/.local/bin/ndu update`

The test verified managed mesh activation on the normal route, no optional prompts or managed unit in binaries-only mode, and preservation of the skill choice on refresh. This verifies the printed-command correction. Running all three commands from both native installation modes and checking signed transitions with saved choices and an edited unit still belong to [#182](https://github.com/ndx-au/ndu/issues/182) and [#184](https://github.com/ndx-au/ndu/issues/184).

## LAN refusal guidance

In a fresh home with failing service-manager and Tailscale stubs, start the compiled `meshd run --auto --persistent`. Query `ndu mesh status --json` before and after `ndu mesh lan deny` and check the text output with `ndu mesh status`. The undecided control reported `lan-consent-required` and advised running `ndu mesh lan allow` to share metrics. After refusal, the JSON saved `deny` for the current scope, reported LAN inactive with `lan-denied` and showed tailnet inactive with `tailscale-status-unavailable`. A TCP connection to `198.18.20.2:43111` failed. Both output formats explained that LAN sharing was off by choice, no tailnet listener was active, and the operator could keep local monitoring or run `ndu mesh lan allow` on this network.

The saved-deny guidance correction passed. The cross-entry-point diagnostics matrix, deliberate mismatch controls and native Linux and macOS qualification remain open in [#183](https://github.com/ndx-au/ndu/issues/183) and [#184](https://github.com/ndx-au/ndu/issues/184).
