# NDU fleet integration

The checked-in [compatibility matrix](../protocol/fixtures/p04-compatibility.json) records Mesh v1 fixture eligibility for the NDU installer, three passive producers and two read-only viewers. It uses the branch-independent content hashes and source revisions for the NDU fixtures. The versions come from the [P01 synthetic installer manifest](../scripts/fixtures/p01-synthetic-release.json).

| Fixture role | Pinned version | Required Mesh v1 capability |
| --- | --- | --- |
| Ops Mon producer | 0.2.0 | `ops-mon.sample` |
| Ops Mon viewer | 0.2.0 | `ops-mon.sample` |
| Resource Cop pressure provider | 0.2.1 | `resource-cop.pressure` |
| Sleepi aggregate provider | 0.2.3 | `sleepi.aggregate` |
| Ops Man viewer | 0.2.2 | `ops-man.inspect` |

Each fixture role accepts versions from 0.2.0 inclusive up to 0.3.0 exclusive. The checker evaluates the protocol major, advertised capability and version independently for each role. It distinguishes absent participants, unknown versions and majors, unsupported capabilities and versions outside the range. Unsupported mesh selections leave other role results available.

```sh
python3 -B protocol/fleet_compatibility.py
```

The checker uses Python 3.11 or later and files inside the checkout. For an alternate input, `--participants` accepts a JSON object keyed by role name. A role value contains its `version` and a `capabilities` array. An omitted role means the participant is missing. The command emits a per-role report and returns 2 when any role cannot participate. Invalid matrix pins fail with a diagnostic before selection.

The matrix also records the four published `v0.1.0-alpha.3` release tags, GitHub's SHA-256 metadata for each checksum asset and a representative artifact, and the sibling qualification links. Native compatibility with a meshd candidate remains unknown for those published artifacts until the aligned LAN and tailnet trials. See [P04-S05](https://github.com/ndx-au/ndu/issues/50).

## Offline provider and viewer fixture

From a standalone checkout, run the producer and start both fixture viewer processes.

```sh
python3 -B protocol/fleet_fixture.py simulate
```

The producer adapts independently pinned fixtures for Ops Mon samples, Resource Cop pressure and Sleepi aggregate status. The Ops Mon viewer and Ops Man inspector each read a validated snapshot. A reader can stop and exit without changing the producer or the other reader. Use `--viewer ops-mon` or `--viewer ops-man` to launch one reader, or run each operation independently.

```sh
python3 -B protocol/fleet_fixture.py produce --without sleepi --no-mesh \
  | python3 -B protocol/fleet_fixture.py view ops-man
```

`--without` models an absent provider. `--source TOOL=PATH` replaces one provider with a disposable fixture, and `--participants` uses the same role input as the matrix checker. The producer reports each source state, forwards only schema-valid compatible providers to the simulated mesh and preserves local inspection when mesh is unavailable. For example, a stale pressure snapshot remains visible with stale freshness, while an unknown, missing or malformed provider contributes no fields to that mesh snapshot.

These commands exercise NDU fixture readers and producers with local subprocesses and no sockets. The packaged daemon and independent native viewers have separate acceptance in [P04-S04](https://github.com/ndx-au/ndu/issues/49) and [P04-S05](https://github.com/ndx-au/ndu/issues/50).
