# Phase fix ledger · P29

- **Phase** `P29` · Live provider integration
- **Pass** 3
- **Production candidate** signed `6fd2987`, including the viewer fix and broker fix `28ad062`
- **Verification harness** signed `3eabdd2` · Linux x86-64, two offline installs, loopback-only network namespace
- **Verdict** `NEEDS_FIXES`

| Slice | Issue | State | Pass 3 result |
| --- | --- | --- | --- |
| P29-S01 | [#170](https://github.com/ndx-au/ndu/issues/170) | Closed | Installed live CPU and memory, source windows, single sampler, capability scope, standalone and cancellation passed. |
| P29-S02 | [#171](https://github.com/ndx-au/ndu/issues/171) | Open | Packaged foreground publication, replay, unsupported version, private input, partial input, expiry, standalone and restart passed. The managed launch and component pressure, incident and exporter checks remain on [#155](https://github.com/ndx-au/ndu/issues/155). |
| P29-S03 | [#172](https://github.com/ndx-au/ndu/issues/172) | Closed | Installed wake, measured zero, unsupported, expired and private passive samples, held-read cancellation, and live LAN consent withdrawal and recovery passed. [Installed consent evidence](docs/ux/provider-consent.md) |
| P29-S04 | [#173](https://github.com/ndx-au/ndu/issues/173) | Open | The combined installed Linux harness passed both viewers, replay and discovery, public network projection, raw IPC and installed viewer backpressure, cleanup and independent local sampling. The Resource Cop qualification on #155 and its suite handoff on #171 remain prerequisites. |

## Verification findings

- [x] **F01** · Both installed viewers rendered live CPU and memory. Independent `/proc/stat` comparisons used 204–206 ms windows across idle, load, a resident 256 MiB allocation and release. The maximum CPU difference was 0.21 percentage points and the maximum available memory difference was under 28 MiB. The receiver showed distinct disabled, warming and measured-zero states. Seventeen producer launches used one stream with a minimum 4.99 s between starts and zero overlap. The installed standalone display and `--sample` worked with no broker. The unsupported-only IPC subscription received no provider rows while the mixed subscription retained only supported CPU and memory.
- [ ] **F02** · Resource Cop's partial ingress closed in 2,039 ms and its seeded aged result expired after 10.0 s while both siblings continued. Sleepi changed from zero awake to one awake through the receiver and omitted unsupported, expired and private passive responses with Ops Mon still live. The held-read timeout was 507 ms and shutdown cancelled a held read in 17 ms. The separate installed Sleepi LAN retest observed consent withdrawal close the established stream within 101 ms and reapproval restore a fresh receiver aggregate in 5.133 s. The managed Resource Cop launcher and controlled pressure, incident and exporter cases remain on #155 and block #171.
- [x] **F03** · In the combined run, an unread raw IPC subscriber advanced from sequence 0 to 4, matching the reference, and the assertion rejected an intermediate frame. The fixed broker reaped a held sampler in 31 ms after the final subscriber disconnected. The independently reinstalled signed `364e56c` baseline took 1,997 ms and failed the same 300 ms check. The public decoder rejected private and unsupported frames, and the local assertion rejected a disposable command that required a broker. For the independent viewer rerun, the offline installer verified the signed test manifest and matched asset digests in both homes. `python3 -B scripts/m7-provider-controls.py "$TMPDIR" --viewer-only` suspended the installed Ops Man viewer at sequence 2. The independent receiving subscription advanced to sequence 6. The first and only new draw during the three-second observation showed sequence 6 with fresh CPU aged 568 ms. The assertion rejected an injected intermediate draw. The signed `421b87e` known-bad install failed the same check by drawing stale sequence 4 at 15,125 ms against reference sequence 7. [Installed controls](docs/ux/provider-controls.md)

P29 remains open. Verify the managed Resource Cop launcher and controlled pressure, incident and exporter cases on #155, then reconcile the suite handoff on #171 before closing the integrated gate on #173.

[Installed controls and reproduction commands](docs/ux/provider-controls.md) · [Pass 1 observations](docs/ux/providers-retest.md)
