# Phase fix ledger · P29

- **Phase** `P29` · Live provider integration
- **Pass** 2
- **Production candidate** signed `421b87e` with broker fix `28ad062`
- **Verification harness** signed `54f6286` · Linux x86-64, two offline installs, loopback-only network namespace
- **Verdict** `NEEDS_FIXES`

| Slice | Issue | State | Pass 2 result |
| --- | --- | --- | --- |
| P29-S01 | [#170](https://github.com/ndx-au/ndu/issues/170) | Closed | Installed live CPU and memory, source windows, single sampler, capability scope, standalone and cancellation passed. |
| P29-S02 | [#171](https://github.com/ndx-au/ndu/issues/171) | Open | Packaged foreground publication, replay, unsupported version, private input, partial input, expiry, standalone and restart passed. The managed launch and component pressure, incident and exporter checks remain on [#155](https://github.com/ndx-au/ndu/issues/155). |
| P29-S03 | [#172](https://github.com/ndx-au/ndu/issues/172) | Open | Installed wake, measured zero, unsupported, expired and private passive samples and held-read cancellation passed. Live consent withdrawal and recovery remain on [#159](https://github.com/ndx-au/ndu/issues/159). |
| P29-S04 | [#173](https://github.com/ndx-au/ndu/issues/173) | Open | The integrated Linux harness passed both installed viewers, replay and discovery, public network projection, raw IPC backpressure, cleanup and independent local sampling. The installed viewer backpressure control and component handoffs remain open. |

## Verification findings

- [x] **F01** · Both installed viewers rendered live CPU and memory. Independent `/proc/stat` comparisons used 204–206 ms windows across idle, load, a resident 256 MiB allocation and release. The maximum CPU difference was 0.21 percentage points and the maximum available memory difference was under 28 MiB. The receiver showed distinct disabled, warming and measured-zero states. Seventeen producer launches used one stream with a minimum 4.99 s between starts and zero overlap. The installed standalone display and `--sample` worked with no broker. The unsupported-only IPC subscription received no provider rows while the mixed subscription retained only supported CPU and memory.
- [ ] **F02** · Resource Cop's partial ingress closed in 2,069 ms and its seeded aged result expired after 10.0 s while both siblings continued. Sleepi changed from zero awake to one awake through the receiver. It omitted unsupported, expired and private passive responses with Ops Mon still live. The held-read timeout was 508 ms and shutdown cancelled a held read in 16 ms. Finish the managed Resource Cop launcher and controlled pressure, incident and exporter cases on #155 and the consent withdrawal and recovery case on #159.
- [ ] **F03** · An unread raw IPC subscriber advanced from sequence 0 to 6, matching the reference. The same decision rejected an intermediate frame. The fixed broker reaped a held sampler in 31 ms after the final subscriber disconnected. The independently reinstalled signed `364e56c` baseline failed the same 300 ms check and took 1,997 ms. The public decoder rejected private and unsupported frames. The local assertion rejected a disposable command that required a broker. The installed viewer PTYs rendered live values during normal consumption. Pause and resume an installed viewer and check that it renders the latest sample without replaying intermediates.

[Installed controls and reproduction commands](docs/ux/provider-controls.md) · [Pass 1 observations](docs/ux/providers-retest.md)
