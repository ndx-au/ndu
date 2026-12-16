# Read an SSH target

Use a trusted SSH alias you already have permission to access. The remote account needs a verified host key, noninteractive SSH access and Ops Man v1 on its noninteractive shell path. The alias is the displayed identity. Use one stable alias per machine. Do not use sensitive values in alias names. SSH configuration, its hooks and the remote installation must be trusted.

```sh
ops-man capabilities --host east --json
ops-man status --host east --json
ops-man services --host west --id cache --json
ops-man events --host east --source rcop --limit 10 --json
ops-man tui --host east --host west
```

One CLI invocation reads one alias. For simultaneous reads, launch separate invocations. In the terminal, supply up to eight distinct aliases. Start on the first and use **[** and **]** to switch between them and the local machine. Each tab remembers its own view, filter and selection. Aliases over 14 characters occupy a dedicated header row so their full names stay visible while you edit filters and inspect results. The highlighted tab is the only one that requests new samples. Use **r** to refresh, **6** for diagnostics and **q** to quit. If a read is still in flight the terminal restores immediately but process exit can wait up to the remaining collection timeout.

Aliases must begin with an ASCII letter or digit, use only letters, digits, dots, underscores or hyphens and fit 63 bytes. `local` is reserved. Omit `--host` for ordinary local operation. An SSH session accepts no actions, controls, fixtures, export, replay or multi-sample reads. Use an existing interactive SSH session for local-only operations.

The [v1 envelope](schema-v1.json) gives the alias in `host`, including for source errors. Keep the alias with every result. Group entities by host, provider and ID. Include boot ID and other provenance when available for events. The client sets `data.clock_uncertain` and marks events with the same flag. Time overlap across machines cannot establish causation.

Exit 2 indicates invalid arguments. Exit 3 retains partial evidence. For exit 4, check the source states. An SSH error may mean the host is down, access was refused, host verification failed or the command could not start. Check access and the remote binary independently. An unsupported response needs a compatible v1 peer. Check for shell banners on stdout if responses are malformed. Reads have a five-second deadline and a 1 MiB limit. The TUI backs off failed connections for 5, 10, 20, then 40 seconds. There is no local fallback. See the [transport decision](decisions/0007-ssh-targets.md).

## Verify locally

Use Linux and the project [Python test dependencies](terminal.md). Set OPS_MAN to the absolute built executable. The first test uses an isolated recording transport. The second uses two real SSH endpoints on private loopback with ephemeral server keys, dedicated client configuration and an installed Ops Man copy per target. Each command runs in its target's own isolated Linux filesystem, process and network namespaces with a synthetic status provider. This tests the SSH protocol and isolation on a single Linux kernel. It does not qualify a production fleet or physical network.

```sh
python3 scripts/check_remote.py "$OPS_MAN"
# Requires OpenSSH, iproute2, bubblewrap, available user namespaces and AsyncSSH 2.24.2.
export OPS_MAN
unshare -Urn sh -ec 'ip link set lo up; exec python3 scripts/qualify_remote.py "$OPS_MAN"'
```
