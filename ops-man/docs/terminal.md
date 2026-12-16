# Using the console

Run `ops-man tui --fixture demo` in an interactive terminal (or `ops-man tui --mesh --fixture demo` for the offline mesh floor demo). The demo header shows DEMO and READ-ONLY. Press Enter on Overview to inspect the waiting service. Its reason comes from Sleepi. The admission pane shows Resource Cop's report separately. See the [Ops Man wiki](https://github.com/ndx-au/ops-man/wiki) for operator guides.

- Use **1–6** to open Overview, Resources, Services, Workloads, Events and Diagnostics. Tab switches focus between navigation and content. Left and right move between views.
- In Services, Workloads or Events use up and down to select, **s** to switch sort order and Enter to inspect. Selection follows the ID. If it disappears the inspector closes and the console explains why.
- Use **/** for a case-insensitive substring filter. Try `wait` in Services or `rcop` in Events. Enter applies it, Esc clears it. While typing, **q** is text.
- **r** requests a refresh. The console schedules another five seconds after a result arrives. The number after Refresh counts completed samples. Times ending in Z are UTC. **6** shows the most recent good sample per provider.
- **?** opens view help. Esc backs out. **q** exits. Ctrl-C interrupts even during text entry.

Try `--fixture partial`, `--fixture sleepi-stale` and `--fixture none` to compare a missing provider, old evidence and no evidence. N/A is unknown. A successful read of a provider does not establish machine health.

Use `--ascii` for plain characters and `--no-color` or `NO_COLOR=1` for monochrome displays. The full layout starts at 80×24. The compact layout starts at 32×12 and retains view shortcuts, host identity and help. Resize to 80×24 to review and confirm a local action. [NDU branding](branding/README.md) adapts cleanly between `NDX // OPS MAN`, `[NDX] OPS MAN` under `--ascii`, and full `ndx-ascii-78.txt` / `ndx-ascii-80.txt` marks on tall Unicode terminals (`>= 80×42`). At 110 columns and above, inspection keeps the list visible. The [design notes](decisions/0002-terminal.md) explain the terminal adaptations.

See [local controls](actions.md) for opt-in service previews and confirmation.

## Reproduce the terminal checks

On Linux install [pyte](https://pypi.org/project/pyte/) 0.8.2 in your Python environment. Build from a locked checkout and run the harness with the resulting executable.

```sh
cargo build --locked
python3 scripts/terminal.py "${CARGO_TARGET_DIR:-target}/debug/ops-man" --controls
```

The harness uses a real pseudo-terminal, verifies screen cells and compares terminal settings before and after exit. The controls flag additionally compiles a temporary offline copy of the source with synthetic reports, an error path and switchable defects. First it tests that copy with the defects disabled. Then it expects failed checks for row-index selection, skipped restoration, an absent resize warning and terminal escape leakage. Set TMPDIR to a private build directory with room for an extra debug build.

The checked-in [80×24 overview](terminal/overview-80x24.txt), [80×24 inspection](terminal/detail-80x24.txt), [120×40 overview](terminal/overview-120x40.txt) and [120×40 inspection](terminal/detail-120x40.txt) are plain cell captures of fixture-1. Use `--captures DIRECTORY` with an existing directory to write fresh examples.

## Inspect and recover

On Overview press **w** to inspect the first workload or **Enter** to inspect a waiting service. A HISTORY label means that the last journal frame supplies the values. Use Resources to check observation age before interpreting the numbers. On Events, inspect the source, observation time and boot ID when available. Local observations are described in [Reading events](contracts.md#reading-events).

During collection a provider can show LOADING or PREVIOUS. PREVIOUS means the last report is still visible while the provider catches up. After a deadline expires, use **6** for diagnostics. Check the installed clients, journal access and Sleepi configuration using `ops-man doctor --json`. The console backs off on repeated failures for up to 40 seconds. Press **r** after correcting the problem. A new process starts with a fresh retry window. Keep stale data separate from current host health.

Use [incident review](incidents.md) for a keyboard walkthrough of linked evidence, uncertain ordering, gaps and offline replay.

For [remote inspection](remote.md) use **[** and **]** to switch between explicitly named targets and the local machine. Filters and selections stay with their target.

## Live NDU mesh viewer

For a read-only summary from a running NDU mesh daemon, run
`ops-man --mesh --json`. This command collects available peer summaries for up
to 500 milliseconds. For the floor view, press **f** in the normal TUI or run
`ops-man tui --mesh`.
The TUI can start a `meshd` executable installed alongside `ops-man`.
The local dashboard stays available while the broker starts or reconnects. The
Fleet view shows how many peer identities the console has seen, which peers have
fresh measured fields, and which peers are stale. It accepts the broker's
read-only summary subscription. Use `--standalone` to skip broker acquisition.
Fixture, archive replay and configured SSH sessions have their own explicit
sources. Inspect broker policy and ownership with `ndu mesh status`.
Both use the owner-scoped observer socket at `$XDG_RUNTIME_DIR/ndu/meshd.sock`.
When `XDG_RUNTIME_DIR` is unset or empty, the runtime directory is
`$HOME/.local/state/ndu/run`. Setting an absolute socket path in
`NDU_MESHD_SOCKET` connects to that socket without starting a broker. Connect to the observer
socket when using a daemon configured with a separate Resource Cop ingress.
The observer subscription closes when the CLI returns or the TUI exits.

The Linux local-IPC qualification harness exercises the installed CLI and two
TUI viewers against pinned executables. Pass the observer-capable `meshd` and
the Resource Cop client and daemon from their reviewed revisions. Use a short
private `TMPDIR` to fit platform Unix socket path limits. Install `pyte` in the
test environment.

```bash
python3 scripts/check_p14_live.py "$OPS_MAN" "$MESHD" "$RESOURCE_COPD" "$RCOP" \
  --old-ops-man "$PRE_SUBSCRIPTION_OPS_MAN"
```

This measures Unix IPC with live Resource Cop data on a shared Linux kernel.
LAN, tailnet and mixed-platform qualification use separate trials.
