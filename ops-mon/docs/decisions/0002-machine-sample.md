# Versioned local machine samples

Ops Mon exposes one shared local observation producer for the dashboard and for
passive machine consumers (meshd adapters). The machine document uses schema
`version` 1. Field names carry units (`age_ms`, `cpu_percent`,
`memory_available_bytes`, and the remaining R3 counters with the same suffix
style). Unavailable and first-delta unknowns are omitted and listed under
`unavailable`. Disabled swap is listed under `disabled`. Missing never becomes
zero.

The document aligns with the ops-mon provider object in ndx-au/ndu revision
09d0941 `protocol/examples/summary.json` without requiring a sibling checkout;
a pinned copy lives under `fixtures/ndu-09d0941/`. Opt-in `--mesh` lease and
fixtures-first peers are covered in `docs/decisions/0003-mesh-lease.md`.

One bounded sampling loop serves every in-process subscriber for a host.
Subscribers observe the latest frame only. Dropping the last subscriber cancels
and joins the sampler. The fixed passive CLI entry point is `ops-mon --sample`.
