# Independent installer and mesh policy retest

The trial used Debian 13.8 x86-64, fresh homes and owner-only runtime directories in private scratch storage. Service managers were simulated. Network listeners ran inside a private Linux network namespace.

## Signed package and first use

At `4912be6`, `cargo test --locked --offline --test p04_package` passed six tests with one fixture export ignored. The signed fixture installs through the native updater and the piped shell bootstrap. The PTY test exercised a normal install, `--quiet` and `--binaries-only`. Normal installation generated a user unit with `meshd run --auto --persistent` and used the simulated systemd manager to verify activation. Quiet mode skipped optional prompts and still created the mesh unit. Binaries-only mode skipped both the unit and optional prompts. Refresh preserved skill choices. A separate fixture exercised `--standalone --quiet`, confirmed withdrawal of the managed unit and retention of the disable marker across refresh, then exercised `ndu mesh enable`. The suite also checked package rollback and preservation of separately owned service definitions.

The piped-bootstrap test passed again at `8b1b97c` in the identified-LAN namespace below. The install read a LAN refusal on the controlling terminal and saved it alongside the separate skill choice. `sh -n install.sh` and `shellcheck install.sh` passed.

## Runtime and status

Build with `cargo build --locked --offline --bins`. In `unshare -Urn`, bring up loopback, create the veth pair `lan0` and `lan1`, and bring up both ends. Set `198.18.20.2/24` on `lan0`, add a default route via `198.18.20.1` and set a permanent neighbor at that gateway with MAC `02:00:00:fe:01:11`. Start with a fresh `HOME`, an absolute `XDG_CONFIG_HOME` and a private `XDG_RUNTIME_DIR`. Name the CLI `ndu` and link the built daemon to `$HOME/.local/share/ndx-dev-utils/current/meshd` so the CLI uses the locally built executable. Place failing `tailscale` and `systemctl` stubs first in `PATH`.

At `8b1b97c`, start `meshd run --auto --persistent` and poll `ndu mesh status --json` after each change. Attempt a TCP connection to `198.18.20.2:43111` as an independent listener check.

| Operator action | Observed result |
| --- | --- |
| Start with fresh policy | Tailnet status was unavailable from the stub. LAN needed consent and the TCP connection failed. |
| Run `ndu mesh lan deny` | LAN reported a saved refusal and the connection still failed. |
| Run `ndu mesh lan allow` | LAN reported active and the TCP connection succeeded. This is the control for the inactive-listener checks. |
| Replace the permanent neighbor with MAC `02:00:00:fe:01:12` | The saved approval remained associated with the former scope. The new scope was undecided and the TCP connection failed. |
| Approve the new scope and run `ndu mesh disable` | Approval restored the listener. Disable then closed the TCP listener, removed the local socket and stopped the automatic broker. Starting it again exited 1. |
| In a fresh policy state, start `meshd run --persistent`, then run `ndu mesh disable` | Automatic policy reported standalone. The manual broker and owner-only socket survived. Status continued to report the external persistent broker as running. |

The final manual-broker check caught two defects during review. At `4912be6`, disable made the already-running manual broker exit even though no service manager was called. `ad75402` limited automatic opt-out enforcement to automatically started brokers. After that change, CLI status still reported a stopped broker when a live manual broker was present. `8b1b97c` preserved local observation under opt-out and passed the status and lifecycle checks.

`cargo test --locked --offline --test meshd_ipc -- --test-threads=1` passed 12 tests at `8b1b97c` inside a private network namespace. Two explicit-network fixture tests remained ignored in that run. An intermediate parallel run hit one connection reset in the stale-endpoint recovery test. The serial rerun passed that test.

This evidence covers Linux package and policy behavior with simulated managers and a controlled network. Native launchd, live tailnet routing, two physical hosts and traffic accounting remain part of the separate qualification.
