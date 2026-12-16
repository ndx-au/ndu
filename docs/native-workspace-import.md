# Native workspace import

The suite workspace keeps the installer and meshd at the repository root. Cargo's default package is the installer package, so an existing root Cargo command continues to operate on that package. Use `cargo test --workspace --locked` to check all members or select an individual package with `-p`. Product release gates remain attached to their own roadmaps. NDU Build remains a separate repository and communicates through the pinned SSH worker protocol.

| Product path | Signed source revision | Original project |
| --- | --- | --- |
| `sleepi/` | `3ddc87ed9fb4ce10f44fe3367e0c9a2ede83780a` | [Sleepi](https://github.com/ndx-au/sleepi/tree/3ddc87e) |
| `resource-cop/` | `63156fb0c79a30ef924c6a6d952ec3cfea8efa4a` | [Resource Cop](https://github.com/ndx-au/resource-cop/tree/63156fb) |
| `ops-man/` | `a88ec39c71bf6a192df4ecd4a945d52d7be74a66` | [Ops Man integration candidate](https://github.com/ndx-au/ops-man/pull/79) |
| `ops-mon/` | `dc1f2b45a33b6ca2e6da4961e1bdd5990f2928fa` | [Ops Mon](https://github.com/ndx-au/ops-mon/tree/dc1f2b4) |

The initial import commit, `9ef4262`, contains tracked files from the signed source pins. It omits the standalone lockfiles and workflow definitions, which are consolidated at the root. It contains the reviewed Ops Man candidate, including its retained P15 evidence gap. The Python Sleepi tree is retained for reference and migration evidence. Native Sleepi remains the shipped runtime.

The workspace pins Rust 1.97.1, edition 2024 and Cargo resolver 3. Resource Cop's virtual manifest is now represented in the root membership and dependency tables. The dashboard Crossterm sources differed only in patch documentation. The workspace patch contains both patch notes and the shared source tree. The root MIT declaration covers first-party packages. Product and vendor license notices travel with their respective sources.

The initial shared lock retains every published registry package identity and
version from the NDU, Sleepi and Ops Mon snapshots. Eight Ops Man and 25 Resource
Cop registry package entries are absent from the shared lock because they were
replaced or unified. The Resource Cop count includes the registry Crossterm
replaced by the local patch. Validate the locked workspace and native packages
together before release.

Use `map:sleepi`, `map:resource-cop`, `map:ops-man`, or `map:ops-mon` to select a product roadmap. Imported issues, exit reports and progress entries describe their original projects. Resolve historical issue identifiers against the full original repository URL; identical issue numbers in other product histories refer to different work.

The pre-import integration base is signed NDU commit `dfd7d8a`, the source of NDU alpha.4. The original Git history, tags and issue records remain in the source repositories. If the workspace fails verification, use the signed alpha.4 releases and the existing installer rollback path to recover product binaries and state. Compare the original source blobs against `9ef4262` for provenance and apply any newer main changes before promoting the workspace.
