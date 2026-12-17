# WSL 2 standalone trial

On an x86-64 Linux guest, `wslinfo --networking-mode` reported NAT. We unpacked the Linux x86-64 [candidate artifacts](https://github.com/ndx-au/ndu/actions/runs/49831353160) from signed revision `0cbebef`. SHA-256 sums matched before and after transfer.

| Executable | SHA-256 |
| --- | --- |
| meshd | `76d3f69f193dec35ab9c3afc76ea7ebaeea526cea5f51776e60c2e625e2953fd` |
| ops-mon | `0bf02a9b2e96c3028b8945a001a884ae81a84084dee665e5d9dbc77d823be79b` |

Set HOME, XDG_RUNTIME_DIR and TMPDIR to a private guest directory. Run `meshd lan-scope` and then `ops-mon --standalone` in a 132×36 PTY for eight seconds. Quit with `q`. Repeat and reconstruct the screen from terminal updates.

Both scope checks returned a nonempty identifier. Both viewers exited zero. The reconstructed screen showed local standalone diagnostics with numeric CPU, memory, swap and load readings. The first run left no socket in the private directory. Trial files were removed.

A guest scope identifier alone does not establish physical LAN reachability. This trial covers standalone execution only. The installer, service manager, traffic isolation, Windows forwarding, multicast discovery and peer telemetry remain unverified. No firewall or networking settings changed.
