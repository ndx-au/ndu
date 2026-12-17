# Physical LAN trial · partial

On 2026-12-16 UTC, two Linux x86-64 hosts (A and B) and one Apple Silicon Mac (C) shared a physical IPv4 LAN. A and B used Wi-Fi. We used [native artifacts](https://github.com/ndx-au/ndu/actions/runs/49831353160) from signed source `0cbebef` in disposable user homes with the installed command and current-release layout. SHA-256 prefixes for ndu, meshd and ops-mon respectively were `2c3fbbd150d4`, `76d3f69f193d`, `0bf02a9b2e96` on Linux and `0d29272168d4`, `608b26fe9ec2`, `4905d1dde735` on macOS. This trial bypassed the installer and native managers.

## Linux viewer A reading B

After `ndu mesh lan allow` on each Linux host, run plain `ops-mon` in separate 132×36 PTYs. Both reported ephemeral brokers bound only to Wi-Fi. The recorded A terminal started at 16:26:20.13 UTC, showed local diagnostics at +1.06 s and a grid with remote measurements at +3.06 s. We sampled `ndu mesh status --json` alongside one-second /proc/stat deltas and /proc/meminfo MemAvailable. A low-priority single busy loop on B held 128 MiB for 20 seconds.

| Phase | B operating system CPU and available memory | A remote card |
| --- | --- | --- |
| Before | 1.5%, 10132 MiB | 2.05%, 9.9 GiB free |
| Load | 9.8%, 10001 MiB | 10.67%, 9.8 GiB free |
| Recovery | 1.0%, 10133 MiB | 2.05%, 9.9 GiB free |

The card matched B's broker readings rounded to two decimals. OS and broker sampling windows differed. A reported validated LAN transport. After `ndu mesh lan deny` on B the last observed reading aged to 14.643 s. A dropped it at 16:27:36.92 and displayed local diagnostics at 16:27:37.19. After renewed approval, A reported discovery without usable measurements at 16:27:59.15, returned to the grid at 16:28:03.90 and reported sample age 348 ms at 16:28:04.20. Local observation continued throughout.

## Failures and controls

- B discovered A but never displayed a reporting card during the recorded interval. C returned a null LAN scope despite a default IPv4 route and gateway neighbor. A restricted PATH did not isolate C from its tailnet. Its first automatic session bound a tailnet listener with zero peers observed. We stopped that session and excluded it from LAN evidence. With an explicit LAN listener C displayed local diagnostics but no peer.
- As a separate transport control, start `meshd run --listen IFACE=IP:43111 --lan --persistent` on each LAN address. All three reported listening. From each other host send the documented read-only `next` request over TCP with a nine-second timeout. A and C received B's JSON envelope. Both requests to A and both requests to C timed out. This test did not distinguish connection timeout from read timeout or establish a firewall cause.
- In a separate nine-second `ops-mon --standalone` session per host, broker status remained stopped at the five-second check. All viewers exited zero. We stopped the manual listeners, confirmed stopped broker state and deletion of all three private homes. No permanent service or firewall changes were made.

Keep [#178](https://github.com/ndx-au/ndu/issues/178) and [#179](https://github.com/ndx-au/ndu/issues/179) open. Repeat after resolving Mac scope detection and asymmetric delivery. Physical packet accounting, outside-scope controls, separate tailnet qualification, native installation and the integrated provider gate remain outstanding.
