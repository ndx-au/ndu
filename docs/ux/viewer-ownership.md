# Two installed viewers on Linux

Partial evidence for [#180](https://github.com/ndx-au/ndu/issues/180) at `296d959`. Download the five Linux x86-64 bundles from [native artifacts](https://github.com/ndx-au/ndu/actions/runs/49827357577), remove the platform suffix from executable filenames and restore executable permissions. Run `scripts/m7-provider-package.py` with an empty private root and that binary directory. Its offline test signature and both installed home digest checks passed.

| Binary | SHA-256 |
|---|---|
| ndx-dev-utils | abd6846d1697ffa1a4fd0330218fab196d02f3ef8852ec690c2978d3ed1e212c |
| meshd | 6cf10f931d5df2daa6c425ed0721b1d1f69438a43e215f14b8f3ca87c4fd3376 |
| ops-man | 8191a30b60fae220396bfdc9a1f05412cfa4e7027d8a7dcd8744011daf09810b |
| ops-mon | 0bf02a9b2e96c3028b8945a001a884ae81a84084dee665e5d9dbc77d823be79b |

Use separate user, PID and network namespaces with private procfs and loopback only. Set the matching HOME and XDG_RUNTIME_DIR, put the installed bin directory first and put a logging systemctl stub returning 1 before system paths. No manager calls were logged for these unconfigured homes. Give each process a separate drained 120×35 PTY. Sample ps, ss -xlp, ss -tunlp and `ndu mesh status --json` 1.3 seconds after each launch and exit. Send q to the first viewer and then the second. All eight viewer exits returned zero. PIDs below are namespace-local.

| Start order | With both viewers | After first exit | After second exit |
|---|---|---|---|
| ops-mon 3, ops-man tui 44 | One ephemeral broker 6 | Same 6 with Ops Man | Stopped, no listeners |
| ops-man tui 3, ops-mon 46 | One ephemeral broker 8 | Same 8 with Ops Mon | Stopped, no sockets, waitpid returned (8, 0) |
| Manual meshd run --auto --persistent 3, ops-mon 13, ops-man tui 44 | One external persistent broker 3 | Same 3 | Same 3 until test teardown |
| Both with --standalone, Ops Man 3 then Ops Mon 21 | No broker | No broker | No broker |

The live brokers held meshd.sock, meshd-control.sock and mesh-summary.sock. No broker TCP or UDP listener appeared. The first harness left the exited orphan as a zombie under namespace PID 1 until namespace teardown. The reverse-order harness explicitly reaped it. The stopped diagnostic agreed with loss of sockets in both orders.

The manual control establishes preservation of an external broker. Native systemd and LaunchAgent ownership, a failing configured manager, edited units, upgrade and rollback, disable and re-enable, and traffic on eligible networks need separate evidence. Loopback isolation cannot prove that no network call was attempted.
