# Linux candidate handoff and transition trials

The [native artifacts](https://github.com/ndx-au/ndu/actions/runs/49827357577) came from signed commit `296d9593570cb75540d4c41222b789084065924c`. Download the five bundles matching `*-linux-x86_64`, strip the platform suffix and set executable permissions. Use [the offline package harness](../../scripts/m7-provider-package.py) with private temporary homes and the following SHA-256 values.

```text
6cf10f931d5df2daa6c425ed0721b1d1f69438a43e215f14b8f3ca87c4fd3376  meshd
abd6846d1697ffa1a4fd0330218fab196d02f3ef8852ec690c2978d3ed1e212c  ndx-dev-utils
8191a30b60fae220396bfdc9a1f05412cfa4e7027d8a7dcd8744011daf09810b  ops-man
0bf02a9b2e96c3028b8945a001a884ae81a84084dee665e5d9dbc77d823be79b  ops-mon
870b8c4bca2c1147e26fb550386087179304ac6e2ec4f90578e487da3decda9b  rcop
a43f2331a4fdb5b28d1082f3319f06457e8b74f9e4af4faa466ac055c71659ca  resource-copd
a11708ef935cc69fff5d1fd24fbea6234d92027186ef286925b3793a6f67c765  sleepi
```

## Printed commands

Run inside isolated user and network namespaces with no external routes. Install binaries-only through the harness and repeat the same pinned local manifest installation without `--binaries-only` in a fresh home. Simulate systemctl enable, start, disable and active checks with state files in each home. Use a private PID namespace with its own proc mount, loopback and a clean environment for the normal install and command trials. Put the installed command directory first on PATH. Both installs printed all three commands.

| Printed command | Normal | Binaries only |
| --- | --- | --- |
| `~/.local/bin/ndu doctor` | Exit 0, mesh degraded and managed, control socket absent | Exit 0, mesh disabled, control socket absent |
| `~/.local/bin/ops-man tui --fixture demo` | Exit 0 after visible Ops Man frame and q | Same |
| `~/.local/bin/ndu update` | Exit 1, catalogue download failed with curl 6 and wiki guidance | Same |

The demo ran in a 120×40 script PTY with q after one second. Both doctors reported absent provider sockets. Removing the installed directory from PATH made doctor exit 1 with PATH guidance on the binaries-only control. The update trial deliberately lacked DNS and verified the failure route only.

## Signed offline controls

Generate two test manifests from the harness payload by replacing every alpha.999 version with alpha.997 and alpha.998 respectively before signing each with the same disposable Ed25519 key. Install the former, use `ndu update --manifest PATH --pinned-key HEX` for the latter, then run `ndu rollback`. Verify current symlink targets, service file hashes and mesh status. Repeat in separate homes.

- After `ndu mesh disable`, update and rollback both exited 0. The active release advanced to alpha.998 then returned to alpha.997. Mesh stayed disabled at both checkpoints. Update reused all seven binaries.
- With an appended comment in the Resource Cop user unit, update exited 1 and named the edited file with restoration instructions. **The active release had already changed to alpha.998.** Check the current release even after this error. Rollback exited 0 and restored alpha.997. The edited unit's SHA-256 remained identical before update, after failure and after rollback.

These tests used identical executable bytes across test versions and simulated managers. Real service activation, changing executable versions, online channel success, saved LAN and skill preferences and macOS remain outside this evidence for [#182](https://github.com/ndx-au/ndu/issues/182) and [#184](https://github.com/ndx-au/ndu/issues/184).

## Edited unit retest passed at 0cbebef

The independent retest used [Linux x86-64 artifacts](https://github.com/ndx-au/ndu/actions/runs/49831353160) from signed revision `0cbebef92bfd877a1fc91e4de443df4a69dd5379`. The harness verified all seven assets in both private homes. The following SHA-256 values replace the earlier pins for this trial.

```text
76d3f69f193dec35ab9c3afc76ea7ebaeea526cea5f51776e60c2e625e2953fd  meshd
2c3fbbd150d4c1c785cef32186296967be8fe5f24d6395f30976bb4a0d6c4c28  ndx-dev-utils
8191a30b60fae220396bfdc9a1f05412cfa4e7027d8a7dcd8744011daf09810b  ops-man
0bf02a9b2e96c3028b8945a001a884ae81a84084dee665e5d9dbc77d823be79b  ops-mon
474b76a380429465aa858aa41d5a7dfa238d158e8f8fa838364fd48e4b086834  rcop
6fa2e6c782a9254dc394899c2adf57e3587179dcd2152d952e5e64f3fc39ea33  resource-copd
a11708ef935cc69fff5d1fd24fbea6234d92027186ef286925b3793a6f67c765  sleepi
```

The same signed offline control ran in a fresh home with an isolated PID and network namespace and simulated systemctl. Save the original Resource Cop unit, append `# edited by test`, and save the edited bytes separately. Compare the full current symlink target and both file copies at the following checkpoints.

1. Updating alpha.997 to alpha.998 exited 1 with the edited unit path and instructions to restore it. The current target remained exactly the original alpha.997 directory. The edited file was byte-identical to the saved edit.
2. Restoring the original unit and repeating the identical update exited 0 and activated alpha.998. The restored file remained byte-identical to the original.
3. Rollback exited 0 and reactivated the original alpha.997 directory. The original unit remained unchanged.

This resolves the earlier premature switch for this control. The same native-manager and cross-version limits still apply.
