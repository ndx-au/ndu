# Ops Mon, top and atop at 80 × 24

Ops Mon gives an operator a compact host card with utilization, mount occupancy, I/O pressure and sample age. When that card raises a question about a local process, `top` can identify the PID driving CPU or memory use and `atop` can show which devices and processes are doing I/O. Ops Mon's [product requirements](../../ops-mon/PRD.md#r1--purpose-and-boundaries) describe an always-visible host display for comparing configured machines. This trial covers the local workflow and handoff to local diagnostics.

## Reproduce the trial

On 2026-12-16, I ran installed Ops Mon 0.1.0, procps-ng `top` 4.0.4 and `atop` 2.11.1 as the same unprivileged user on Debian 13 Linux. Neither `htop` nor `btop` was available on the host. Each program received a real pseudo-terminal set to 80 columns and 24 rows. I decoded terminal output into screen cells and used a fresh home and XDG config directory. I used a single local host and observed the running system without adding a workload. The comparison covers screen content and keystrokes. Sample times and update intervals differ, so the readings do not establish numeric equivalence.

Use an 80 × 24 terminal. Run the following commands one at a time, allowing several updates before reading the screen. Press `q` from the main view to exit each program.

```sh
ops-mon
top -d 1
atop 1
```

| Operator task | Ops Mon | top | atop |
| --- | --- | --- | --- |
| Decide whether to investigate the host | The default card showed CPU, memory, swap, `/` occupancy, `io stall10s` and one-minute load. The host line kept `OK` and sample age beside the values. CPU began as `?` and became numeric on a later sample. | The header showed load, tasks by state, aggregate CPU states, memory and swap above the process table. `1` switched to per-CPU rows and left fewer lines for processes. | The header showed CPU, load, memory, swap, paging, PSI, disk activity and network summaries. On this host those rows left room for roughly six to eight process rows. |
| Find the PID behind CPU or memory use | `Enter` focused the local card. Its six rows were already visible in Grid and stayed the same in Focus. There was no process table. | `P` ranked by CPU and `M` by memory. `f` confirmed `%MEM` as the active sort after `M`. `H` switched from tasks to threads. | `C` and `M` changed the process ranking, with `CPU` and `MEM` shown in the table heading. |
| Decide whether a storage symptom is capacity, pressure or active I/O | `/` reported occupancy of the mount and `io stall10s` reported pressure. The default local view ended the investigation at those two host-level readings. | The default CPU breakdown included I/O wait. The field picker included process I/O counters. | The default summary showed pressure and disk busy, read, write and latency fields. `D` switched to disk ranking and `d` exposed per-process read and write fields. Some process rows displayed `nopriv` in those fields. |
| Discover an action from the terminal | The footer advertised navigation, mode changes and help. `?` opened a short help view and pressing it again returned to the monitor. `b` removed bars while preserving values. | `?` opened a denser, grouped key reference. `q` returned to the live table. | `?` opened paged help with a visible prompt for the next page. `Space` advanced the help and `q` returned to the monitor. |

Mount occupancy measures space in use. I/O pressure measures the time work stalls. Device busy time and read/write counters help attribute activity. Keeping these labels distinct helps the operator choose a follow-up.

In Ops Mon, `s` showed `SLIDE 1/1` on the local host. Pressing `Space` there left that header unchanged and samples continued updating over the next two refresh intervals. Multiple-host rotation was outside this trial.

## Recommendations for Ops Mon

1. Make the keyboard hints reflect the current mode and available actions. The one-host Grid and Focus footers both advertised host navigation, scrolling and `Space pause`, even with one host and every metric already visible. Prefer a slideshow-specific label such as `Space pause rotation` where rotation is available.
2. Explain the startup CPU state. A compact label such as `sampling…` can tell the operator why the CPU field is waiting for a second reading while the card already reports a fresh sample. Keep distinct labels for metrics that are genuinely unavailable.
3. Keep Focus useful for inspecting a host. In the trial, `Enter` changed the mode indicator and reused the same occupied rows. Where more configured metrics are available, surface the rows hidden in Grid. For a local card that already fits, use the space for concise metric context such as the mount path or the I/O pressure window.
4. Document the handoff from a host symptom to a local diagnostic. The help or operator guide can route CPU and memory attribution to `top` and storage activity to `atop`, while keeping process actions outside the monitor.
