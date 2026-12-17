# Investigating compilation pressure

These examples target the P33 workspace candidate. Use installed help to check support before using them with an earlier release.

## Start with one question

| What do you need to know? | Passive command |
| --- | --- |
| Where is the fleet under pressure? | `ndu --agent` |
| Is this machine stalled? | `ops-mon --agent` |
| What does a specific SSH profile report? | `ops-mon --sample-all --config hosts.json --agent` |
| Which services and providers are available? | `ops-man --agent` |
| Which incidents were recorded? | `ops-man events --agent` |
| What did Resource Cop observe? | `rcop --agent` |
| Is there offline Linux history? | `rcop incidents --history --agent` |
| Which services are asleep or waiting? | `sleepi --agent` |
| Is the broker running? | `meshd --agent` |
| Is a worker configured? | `ndu build --agent` |
| Are the bundled tools present? | `ndx-dev-utils --agent` |

The default fleet read includes local diagnostics. For a single approved remote, run `ops-man status --host ALIAS --agent` instead of sampling unrelated hosts. The SSH profile selects remote telemetry. Local process groups, provider states and worker settings describe only the collecting machine. Mesh continues to carry aggregate data only.

## Read the evidence

PSI measures time blocked on resources. A memory PSI value of 31% means tasks spent part of the sampling interval waiting on memory. It does not identify a responsible compiler. Check the affected host's processes, group identity and incident times before assigning a cause. Process group RSS is a sum and can double-count shared pages. The local scan is bounded and displays at most five groups.

For example, when a remote host shows high memory PSI during a test run, look at that host's events and workloads. A local linker appearing in the same report cannot explain that remote stall. Check `rcop snapshot --json` on the affected host for the admission decision, reasons and retry interval. An offline daemon or a successful history read provides no current admission decision. Respect denials. Before starting an authorized retry, consider a lower job count or an approved worker. The pinned worker protocol cannot establish live queue capacity from a configured alias.

## Terminal controls

Ops Mon and Ops Man can read an existing permitted broker. Opening either viewer never launches it. Use `ops-mon --standalone` or `ops-man tui --standalone` to avoid broker access.

| Key | Action |
| --- | --- |
| h / H | Toggle guidance |
| p | Toggle the pressure or provider alert |
| ? | Show keyboard help |
| / | Filter the Ops Mon grid or an Ops Man list |
| Left / Right | Move between hosts or sections in Ops Mon |
| Enter / Esc | Inspect or return |
| o | Sort the Ops Mon grid |
| s | Sort an Ops Man list or open the existing Ops Mon slideshow |
| q | Quit |

Ops Mon pins the highest qualifying fresh memory or I/O PSI value without moving the selection. Profile warning thresholds override the default 10% viewer threshold. Agent anomalies use a 10% threshold for CPU, memory and I/O stalls. These are inspection cues. Resource Cop determines admission separately.

Resource Cop and Sleepi also accept h or H for terminal guidance. Press Enter after line commands in Sleepi. At small sizes Resource Cop disables freeze and thaw controls. For human CLI output, use `--no-hints` or `NDU_NO_HINTS=1` to suppress follow-up suggestions. Piped output and existing machine modes omit these footers.

## Agent contract v1

One JSON object on stdout contains the tool and version, collection time in Unix milliseconds, freshness, status, capabilities, facts, anomalies, coverage gaps and next actions. The per-probe defaults are 3000 ms locally and 5000 ms for fleet or SSH probes. Use `--probe-timeout-ms` with a value from 1 to 30000 to change the bound. The fleet sampler reserves part of that interval to return completed data.

| Exit | Meaning |
| --- | --- |
| 0 | Complete |
| 2 | Invalid usage |
| 3 | Partial, inspect coverage gaps |
| 4 | Unavailable |
| 77 | Refused agent operation |

For a fleet, pair each host's sample with the ordered columns. In Python, after reading the object into `report`, the following loop prints fresh memory PSI readings.

```python
fleet = report["facts"].get("ops-mon", {})
for host in fleet.get("hosts", []):
    if host["freshness"] == "fresh" and host["sample"] is not None:
        metrics = dict(zip(fleet["columns"], host["sample"], strict=True))
        print(host["id"], metrics["memory_pressure_percent"])
```

A measured zero remains numeric. Null means unavailable. A stale fleet sample is withheld and its age reported separately. Fleet observations expire at ten seconds or earlier if flagged stale. Resource Cop and mesh retain their own source freshness contracts. Historical records carry their own timestamps.

Next actions are argument arrays. Inspect scope, prerequisites, risk and the mutation flag before use. Never automatically execute a returned command. A requested workload, installation or service operation requires separate authorization.
