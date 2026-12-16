# Installed Resource Cop pressure bands

The Linux x86-64 retest used [native CI artifacts](https://github.com/ndx-au/ndu/actions/runs/49856715114) from signed revision `a7b19bc`. The [offline packaging helper](../../scripts/m7-provider-package.py) signed a fresh manifest with a disposable key and matched all installed executables to their manifest digests in both homes.

| Installed executable | SHA-256 |
| --- | --- |
| meshd | `7724c990a08ab1ce31c0a5cf0e5346eae85b9c3984d8a12170f0e7a7817a8265` |
| resource-copd | `a43f2331a4fdb5b28d1082f3319f06457e8b74f9e4af4faa466ac055c71659ca` |

Use the [isolated two-namespace topology](provider-consent.md) and configure a default route and permanent gateway neighbor on each end of the private veth pair. Start both installed brokers with `meshd run --auto --lan-only --persistent` and run `ndu mesh lan allow` in each private home. The service manager was simulated. The two brokers, discovery, provider ingress and TCP exchanges were real. Subscribe to each broker with the `ops-man.inspect` capability. Compare the receiving broker's observations with separate TCP `nxt2\n` and `next\n` requests to the origin.

Start the installed `resource-copd --disable-governor --proc-root FIXTURE --sample-interval-ms 500 --incidents-dir HISTORY`. Change the fixture's memory PSI `some avg10` while leaving I/O and CPU PSI absent. Wait for `rcop snapshot --json` to report the expected private pressure band and for a newer receiving-broker sequence before comparing wire values. The test used no host pressure workload.

| Memory PSI | Private snapshot | Automatic receiver and direct `nxt2` | Legacy `next` |
| --- | --- | --- | --- |
| 0% | `below_advisory` | `normal`, age 412 ms | `normal` |
| 10% | `advisory` | `elevated`, age 431 ms | Resource Cop omitted |
| 25% | `containment` | `high`, age 430 ms | Resource Cop omitted |
| 50% | `emergency` | `critical`, age 430 ms | Resource Cop omitted |
| Missing | No memory pressure value | Resource Cop omitted | Resource Cop omitted |
| 0% restored | `below_advisory` | `normal`, age 431 ms | `normal` |

Both wire formats retained the version 1 envelope and continued carrying Ops Mon. Installed `ops-man --mesh --json` on the receiver reported the elevated sample as fresh at 2,543 ms. A seeded incident remained readable through the local incident command, and every checked summary kept the strict provider field allowlist and excluded its marker. The daemon stayed at `L0_HEALTHY` with zero leases, one sampler and one exporter worker. The sampled exporter queue depth stayed within one slot, and both Resource Cop sockets were removed during shutdown.

## Automatic fallback with an older broker

A separate run used the same private LAN topology and the signed `0cbebef` origin and provider from [older native CI artifacts](https://github.com/ndx-au/ndu/actions/runs/49831353160). The older origin ran `meshd run --auto --persistent`. The receiver remained on signed `a7b19bc` and used `--lan-only`. The older installed `meshd` SHA-256 was `76d3f69f193dec35ab9c3afc76ea7ebaeea526cea5f51776e60c2e625e2953fd`. Each revision was installed under its own offline manifest and private home. The trial captured the request and response bytes only on the test veth. [Pressure extension contract](../../protocol/telemetry.md#pressure-extension-v2)

The current receiver sent `nxt2`, the older broker replied `reason=malformed`, and the receiver sent `next` on the retry and two later probes. The receiver saw normal pressure at 61 ms source age, retained Ops Mon while the older broker omitted Resource Cop at 25% memory PSI, and saw normal pressure restored at 490 ms in the same route session.
