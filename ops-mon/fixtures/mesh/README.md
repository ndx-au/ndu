# Mesh scenario fixtures

Synthetic meshd peer sets for P06. Pin frame shape to ndx-au/ndu revision
`09d0941` (`../ndu-09d0941/summary.json`). Live LAN/tailnet adapters are
recorded separately when unavailable.

| File | Scenario |
| --- | --- |
| `peers-lan.json` | LAN-only peers |
| `peers-tailnet.json` | Tailnet-only peers |
| `peers-overlap.json` | Same installation on LAN and tailnet |
| `peers-spoof.json` | Conflicting spoofed identity labels |
| `peers-multi.json` | Multi-peer grid with partial provider data |
| `unavailable.json` | Explicit meshd-unavailable control |
| `stale-matrix.json` | Timed peer frames for stale/expiry tests |
