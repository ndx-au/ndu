# Installed Sleepi LAN consent retest

The Linux x86-64 retest used the installed suite from signed revision `421b87e` with the final-subscriber cancellation fix. The broker, installer, Sleepi and Ops Man sources were unchanged at the start of the retest, revision `32d8285`. The offline packaging harness signed a fresh test manifest, pinned its key during installation and matched the installed assets to the manifest digests in both homes.

| Installed executable | SHA-256 |
| --- | --- |
| ndu | `25eeb0d8776973e3e4d1fa53ac8d1b26576a1f24594f15c83e8fead7cda22714` |
| meshd | `15954447c5498e47aaf68576d652f77f61d7f0867047a3438f9f6f0a9c6d8dbb` |
| sleepi | `014eea08c9ed4cb99d14320494d17b2bec7fedba98a30ad1d0d5fc657e569f18` |
| ops-man | `2f2f3952d6d6a22a38e2a6a824165deaf3368c44cf74066acdf45fddd4ba9cec` |

Install the candidate with `scripts/m7-provider-package.py` using the signed offline procedure in [P29 installed provider controls](provider-controls.md). Use private homes and owner-only runtime directories. Create the two network namespaces with `unshare -Urn` and a nested `unshare -n`. Give each namespace loopback and connect them with a veth pair. Assign `198.18.20.2/24` to the origin interface and `198.18.20.1/24` to the receiving interface. Give the origin a default route via the receiving address and a permanent neighbor entry matching the receiving interface's MAC. The namespaces contain no physical network interfaces. Put failing `tailscale` and `systemctl` stubs first in the origin's `PATH`.

Use the disposable HTTP service and Sleepi configuration from the existing provider controls. Start installed `sleepi --state-dir TEST_STATE` and `meshd run --auto --persistent` at the origin. Start installed `meshd run --persistent --listen lan1=198.18.20.1:43111 --lan` at the receiver. Subscribe over each broker's Unix socket using the existing controls reader. From the receiver namespace, independently connect to the origin's `198.18.20.2:43111` and send the read-only request `next\n`. Wait for native LAN discovery to register the receiver before asking for the first public frame. Run consent commands through the installed `ndu` at the origin and poll `ndu mesh status --json` in both homes.

| Action | Expected and observed |
| --- | --- |
| Start with an undecided LAN policy | The origin reported `lan-consent-required`, and the independent TCP connection was refused. The local broker supplied the native Sleepi aggregate with zero awake and one asleep, aged 437 ms. |
| Run `ndu mesh lan allow` | The origin reported `lan-approved`. The independent TCP frame and receiving broker each supplied the asleep aggregate at age 437 ms. Sleepi keys were exactly `age_ms`, `awake` and `asleep`. |
| Start the disposable upstream and run the installed `sleepi wake` | The receiving broker supplied `{"age_ms":448,"awake":1,"asleep":0}`. Installed origin `ops-man --mesh --json` reported the Sleepi provider fresh with the same age and counts. Before the Sleepi daemon started, the installed local commands reported offline and unreachable. |
| Run `ndu mesh lan deny` on that scope | The saved decision reported `lan-denied` in 40 ms. A new TCP connection was refused and the existing stream closed within 101 ms. Sleepi and both broker processes remained running, and the origin's local aggregate still reported the awake service. The receiving broker dropped the previously discovered peer after 14.912 s. |
| Run `ndu mesh lan allow` again | The same saved scope and scoped peer recovered with a new transport session. The independent TCP frame supplied the awake aggregate at age 458 ms. The receiving broker returned a fresh awake aggregate at age 432 ms, 5.133 s after reapproval began. |

The broker received native Sleepi observations without provider fixtures. The restart and standalone controls are recorded in [Installed Sleepi policy and runtime parity](sleepi-parity.md). The missing, unsupported, stale and partial provider cases and the cancellation measurements are recorded in [P29 installed provider controls](provider-controls.md). [Sleepi provider handoff](https://github.com/ndx-au/ndu/issues/159) [Broker projection](https://github.com/ndx-au/ndu/issues/172)
