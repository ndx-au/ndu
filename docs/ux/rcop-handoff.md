# Resource Cop installed provider handoff

The independent Linux x86-64 check used the candidate at signed `6fd2987` in private user, PID, mount and network namespaces. The existing [offline packaging helper](../../scripts/m7-provider-package.py) signed a manifest with a disposable key and checked the installed binaries against their SHA-256 digests. The installed `resource-copd` digest was `5ba6f50479214d3d900e7c2fab474dd65320e77e3662e4efe8842a6873157fc5` and the installed `meshd` digest was `15954447c5498e47aaf68576d652f77f61d7f0867047a3438f9f6f0a9c6d8dbb`.

## Managed launch

Reinvoke the offline installer with service setup enabled in one of the isolated homes. Put a recording `systemctl` substitute first on `PATH` and allow the Resource Cop probe, reload, enable, start and active check. Read `ExecStart` from the generated `ndx-resource-copd.service`, expand `%h` to the isolated home and execute the installed command with the same private `HOME` and `XDG_RUNTIME_DIR`. The owned service registry recorded the exact unit text. The executable ran with `--disable-governor` and used the default same-user Unix ingress with mode `0600`. Start the two installed brokers with `meshd run --persistent --listen lo=127.0.0.1:0 --tailnet-directory ADDRESS` using the disposable directory responder from the [provider controls](../../scripts/m7-provider-controls.py). The local and remote subscriptions each observed normal pressure at a source age of 446 ms. The service manager was simulated and the brokers and Resource Cop daemon were real installed processes. Activation and restart under a real user systemd manager remain outside this trial.

Stopping the origin broker removed its producer socket and caused one exporter write failure. The daemon continued serving the local snapshot and incident commands. On origin restart, a normal sample reached the receiving broker at a source age of 1,461 ms. Restarting Resource Cop cleaned up its passive socket and republished normal pressure at a source age of 1,297 ms. Both phases retained zero leases and one upstream sampler. Observed exporter queue depth was zero with one worker.

## Controlled pressure and incidents

In a separate run, the same installed daemon used `--proc-root FIXTURE --sample-interval-ms 500` with governor disabled. The fixture set memory PSI `some avg10` to zero, then 25%, then zero, then removed the memory PSI file and restored zero again. I/O and CPU PSI inputs were absent throughout.

| Memory PSI input | Local `rcop snapshot --json` | Receiving broker |
| --- | --- | --- |
| 0% | `below_advisory` | `normal`, age 428 ms |
| 25% | `containment` | Resource Cop provider omitted |
| 0% | `below_advisory` | `normal`, age 407 ms |
| Missing | No memory pressure value | Resource Cop provider omitted |
| 0% again | `below_advisory` | `normal`, age 405 ms |

The omission check followed a confirmed normal publication in both cases. The fixture used no host workload or containment action. The exporter had published 42 frames by the final sample, with one worker, observed queue depth zero and no connect or write failures. The daemon stayed at `L0_HEALTHY` with zero leases. After stopping the daemon, `rcop incidents --history --last 10 --json` read ten local records, all with outcome `skipped`.

## Contract and remaining qualification

- The [local producer schema](../../resource-cop/docs/contracts/mesh-summary-v1.json) allows pressure bands, governor level and capacity bands. [Mesh v1](../../protocol/schema/summary.schema.json) allows a source age and the single pressure value `normal`. Advisory, containment, emergency and unknown pressure have no public pressure value. The broker [ingress projection](../../src/bin/meshd/ingress.rs) represents these states as an intermediate age-only object. The [production sampler](../../src/bin/meshd/sampler.rs) omits the entire provider in that case, which follows the [participation contract](../../protocol/participation-v1.md). Fleet viewers cannot distinguish elevated pressure from unavailable pressure within this vocabulary. [#171](https://github.com/ndx-au/ndu/issues/171)
- There is no approved incident field in either the local producer schema or the Mesh v1 projection. The seeded record was readable through the installed local `rcop incidents --last 10 --json` and neither subscription carried the marker or an incident field. The requested fleet incident case needs a decision on whether local incident access and absence on the wire satisfy the criterion. Any additional incident aggregate would require a contract change. [#155](https://github.com/ndx-au/ndu/issues/155)
- The [pinned exporter tests](../../resource-cop/crates/resource-copd/src/mesh_adapter.rs) check 150 burst publications into a one-slot adapter, at least 100 coalesced drops, at most one worker, no additional sampler and zero worker, queue and handles after withdrawal. The [cost gate](../../resource-cop/crates/rcop/tests/p17_provider_cost.rs) includes controls for an extra sampler, a 16-item queue and leaked workers and handles. Those source-level tests describe the bounds and failure controls. The installed trial sampled actual counters during low-load operation and a broker outage. Saturation of the packaged exporter was outside this bounded check.
