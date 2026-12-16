# Live Ops Man mesh subscription evidence

The [P14 harness](../scripts/check_p14_live.py) exercised an installed
Ops Man executable, a separately started NDU meshd and a live Resource Cop
exporter on one Linux x86_64 kernel. Binaries came from locked debug builds.

| Executable | Source | SHA-256 |
|---|---|---|
| Ops Man | `3cd0c4b` | `e89218874c5029b6bc95cdde35b97610f6042ccc3e97ca46567b97ae61ce5cef` |
| meshd | `fc3e21c` | `9b88b1c610435655f9364165a324cb50edd0c889c93536c15f7dbd07005c4227` |
| resource-copd | `0358205` | `292cb29709dde4072eb5bb66730822ddb6e99fe16cd62f39b1c617849c8281a5` |
| rcop | `0358205` | `448b4cb78551b0e1a23b85625eb69acae59b59268119c7cc653f2872bcd99744` |

## Run and outcomes

Run the [terminal guide command](terminal.md#live-ndu-mesh-viewer), including
the old Ops Man `44b60e1` executable. The harness starts resource-copd with
its governor disabled, a five-second sample interval and the separate
meshd producer path. meshd uses its default five-second sampler interval,
persistent mode and only private local IPC. The harness supplies no
fixture publisher or network listener.

| Check | Observed |
|---|---|
| Default and missing observer | Default status made no connection to the monitored observer path. Explicit mesh with no daemon returned unavailable. |
| Installed JSON CLI | Fresh Resource Cop provider data. Prior read-first Ops Man failed the same assertion. |
| Concurrent installed TUI viewers | Both rendered sequence 2 in the same session with provider age 545 ms. |
| Closing one viewer | The paused-output viewer exited in 64.13 ms after SIGTERM and released its stream. The surviving viewer rendered sequence 3 with age 547 ms. |
| Closing the last viewer | Ordinary quit took 53.59 ms. The daemon’s descriptors returned to 8 from 10 with both viewers. Keeping a viewer alive failed the idle descriptor assertion. After 11 seconds without a viewer, a new one-shot CLI reported sequence 4. |
| Daemon restart | An existing TUI survived EOF, negotiated a new subscription and displayed fresh data from the replacement daemon in 10.423 s. Closing it took 110.92 ms and returned the daemon to the idle descriptor count. |
| Passive operation and teardown | Resource Cop reported zero startup capacity leases before and after the trial. Viewer workers exited with their processes. All private daemon sockets were removed. |

These measurements cover local Unix IPC and the listed executable digests.
The LAN, tailnet and macOS/Linux field gates remain on their own issues.
The NDU and Resource Cop handoff issues have separate phase reviewers.
