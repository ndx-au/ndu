# Mesh qualification register

The [physical LAN baseline](physical-lan.md) established one-way delivery. The following checks extend that evidence. No host firewall or networking settings changed. Temporary trial homes were removed.

| Finding | Follow-up | Remaining qualification |
| --- | --- | --- |
| Linux inbound connections timed out | Kernel logs confirmed inbound firewall drops for TCP 43111 during the trial. The installer and [troubleshooting guide](https://github.com/ndx-au/ndu/wiki/Troubleshooting) now explain policy requirements. | Repeat with approved temporary exceptions and prove restoration. |
| macOS inbound connections timed out | The application firewall queued both inbound connections and prompted for a decision. No final decision was observed. | Retest with an approved application decision and restore the original state. |
| macOS LAN identity absent | On Apple Silicon, the packaged `meshd lan-scope` returned `lan-neighbor-missing` with the command parser and `lan-neighbor-empty` in three runs of the [native lookup candidate](https://github.com/ndx-au/ndu/actions/runs/49858035993). An independent native route-table read returned the expected neighbor. | Explain the process-specific discrepancy and prove correct identification and withdrawal across network changes. Keep sharing disabled for unidentified networks. |
| WSL 2 NAT | [Two standalone trials](wsl-trial.md) passed. The guest identified a virtual network. | Verify physical reachability separately from guest-local sampling. |
| Elevated pressure ambiguous | [Current and mixed broker trials](pressure-retest.md) passed with controlled pressure inputs. | Verify native service activation and remaining component gates. Legacy viewers still omit elevated pressure. |
| Transport fallback could mask failures | Both single-transport broker modes passed isolated scope checks. Tailnet-only mode without a tailnet client reported the missing listener without soliciting LAN consent. | Measure actual application traffic on both transports independently. |

## Retest procedure

Use four approved participants. Record baseline policy privately before deploying any temporary exception through the approved change process. Keep firewalls enabled. Verify the installed executable digest, native manager ownership and route before each run. Use separate foreground sessions for each [diagnostic transport](../ndx-dev-utils.md#isolate-a-discovery-transport), then repeat with normal automatic launch.

For each ordered pair record discovery, connection establishment, first complete reading, sample age, agreement with independent CPU and memory samples, and bytes by interface. Distinguish connection timeout from read timeout. Withdraw consent, wait for expiry, restore it, restart the broker and verify recovery. Check standalone isolation and cleanup. A failed or unobserved path breaks the streak. Require ten consecutive complete cycles before qualification. Restore the original policy even after interrupted runs and compare it with the baseline. No complete four-participant cycle has passed yet.

Use the [alpha.7 evidence procedure](alpha-7-trials.md) for the current matrix, compatibility controls and offline review.
