# P30 isolated LAN traffic

[Candidate build 49827357577](https://github.com/ndx-au/ndu/actions/runs/49827357577) at `296d959` supplied both Linux x86-64 executables. SHA-256 values for artifact `ndu-linux-x86_64` follow.

- `meshd-linux-x86_64` — `6cf10f931d5df2daa6c425ed0721b1d1f69438a43e215f14b8f3ca87c4fd3376`
- `ndx-dev-utils-linux-x86_64` — `abd6846d1697ffa1a4fd0330218fab196d02f3ef8852ec690c2978d3ed1e212c`

Copy these as `meshd` and `ndu` under a clean private home's `.local/bin`. Point `.local/share/ndx-dev-utils/current` to that directory for CLI lookup. Use the [two namespace topology](provider-consent.md) with failing manager and Tailscale stubs and no provider or second broker. Before bringing up each veth, set `ip link set dev INTERFACE addrgenmode none` in its namespace. This removes background IPv6 traffic seen in the first run. Wait three seconds.

Read `awk '/lan0:/{print $2,$3,$10,$11}' /proc/net/dev` immediately before each action and at interval end. Inspect `ss -lntup`, `ss -xlp`, `ps -p "$pid" -o pid,comm` and `ndu mesh status --json` between intervals. The origin received zero packets in all rows. One persistent broker retained the same PID and Unix listener at all six post-launch checks.

| Action | Seconds | TX bytes | TX packets | LAN sockets at end |
| --- | ---: | ---: | ---: | --- |
| No broker | 5.01 | 0 | 0 | None |
| Start `meshd run --auto --persistent` undecided | 4.01 | 0 | 0 | None |
| `ndu mesh lan allow` | 6.03 | 1070 | 5 | UDP 5353 and TCP 43111 |
| Approved, idle | 12.01 | 882 | 2 | UDP 5353 and TCP 43111 |
| `ndu mesh lan deny` | 4.03 | 108 | 2 | None |
| Denied, idle | 10.01 | 0 | 0 | None |
| Inject one denied-state control datagram | 1.09 | 49 | 1 | None |

The approved sockets were bound to lan0 at 224.0.0.251 and 198.18.20.2 respectively. The two withdrawal packets also appeared in a repeat with identical counters through denied idle. Interface counters cannot identify their payload or prove silence from the instant of refusal. The settled zero-transmit assertion passed at packet count 9 → 9 and rejected 9 → 10 after a separate process sent seven ASCII bytes (`control`) to a UDP receiver on 198.18.20.1 port 9999. The receiver confirmed delivery.

This measures idle discovery and withdrawal only. [#181](https://github.com/ndx-au/ndu/issues/181) remains open for the broader scope and lifecycle matrix, native managers, real tailnet and remaining negative controls. This run bypassed the installer.

## Withdrawal packet classification

A fresh run with the same binary digests and isolated topology reproduced the 108-byte withdrawal delta. A receiver bound only to the synthetic peer's lan1 counted two 54-byte IPv4 IGMPv3 membership reports (IP protocol 2, report type `0x22`), each with a CHANGE_TO_INCLUDE_MODE record (`0x03`). These were multicast membership changes. No UDP or TCP frames arrived in that withdrawal window.
