# Native workspace readiness

This inventory and fixture rehearsal implement [ADR 0001](decisions/0001-native-suite-workspace.md) preparation. The source repositories own their issues, wiki pages, release history and shipping packages until a separately approved cutover.

## Source and rollback inventory

Observed 16 December 2026. Each commit below passed `git verify-commit` with the NDX Agent signer. Revisions are the rehearsal inventory anchors. Refresh them, verify signatures, and record the protected Git refs and prior installable release before an actual migration.

| Owner and roadmap selector | Verified source anchor | First-party licensing and notices | Open qualification |
| --- | --- | --- | --- |
| [NDU issues](https://github.com/ndx-au/ndu/issues) and [wiki](https://github.com/ndx-au/ndu/wiki), suite root | [39a56e1](https://github.com/ndx-au/ndu/commit/39a56e10ec32f774516c998817ef51faaa3beb60) on draft #80; live main [4cd3741](https://github.com/ndx-au/ndu/commit/4cd3741) | MIT, edition 2021. Review scripts, bundled assets and dependency notices when moving to edition 2024. | Native Linux and macOS package/fleet checks, then release and operator decisions. [Fleet](https://github.com/ndx-au/ndu/issues/67) · [Beta](https://github.com/ndx-au/ndu/issues/62) |
| [Sleepi issues](https://github.com/ndx-au/sleepi/issues) and [wiki](https://github.com/ndx-au/sleepi/wiki), `map:sleepi` | [07e7cf7](https://github.com/ndx-au/sleepi/commit/07e7cf7dc6f5369d028e1d295b351ca403454350), native draft [4cf36c5](https://github.com/ndx-au/sleepi/commit/4cf36c51f73886198edfec9bea57a62e62cb6a67) | MIT, edition 2024. Track vendored wheel and dependency notices separately. Rust is the release implementation. Python remains reference material and in the immutable alpha.3 rollback archive. | Native parity, independent packaging and supervised runtime qualification for Linux, macOS, FreeBSD and WSL 2. [P22](https://github.com/ndx-au/sleepi/issues/117) · [Packaging and host gates](https://github.com/ndx-au/sleepi/issues/119) · [Reviewed draft #127](https://github.com/ndx-au/sleepi/pull/127) |
| [Resource Cop issues](https://github.com/ndx-au/resource-cop/issues) and [wiki](https://github.com/ndx-au/resource-cop/wiki), `map:resource-cop` | [63156fb](https://github.com/ndx-au/resource-cop/commit/63156fb0c79a30ef924c6a6d952ec3cfea8efa4a) | The owner authorized MIT and all nine first-party crates declare MIT at this anchor. Preserve historical attribution and required third-party notices. The source uses edition 2021 and declares Rust 1.82. | Native Linux cgroup/observer qualification, macOS and Windows support and WSL behavior as claimed, live mesh and beta review. Evaluate edition migration and substantiate any continued lower minimum independently. [Live evidence](https://github.com/ndx-au/resource-cop/issues/64) · [Handoff](https://github.com/ndx-au/resource-cop/issues/95) · [Beta](https://github.com/ndx-au/resource-cop/issues/85) |
| [Ops Man issues](https://github.com/ndx-au/ops-man/issues) and [wiki](https://github.com/ndx-au/ops-man/wiki), `map:ops-man` | [44b60e1](https://github.com/ndx-au/ops-man/commit/44b60e187a005e41e4e71f7421a4c90df4c85993) | MIT, edition 2024. Preserve the bundled Crossterm license and patch provenance. | Package/provider review, cross-platform Linux/macOS live viewer acceptance, public beta. [Package](https://github.com/ndx-au/ops-man/issues/41) · [Live fleet](https://github.com/ndx-au/ops-man/issues/74) · [Beta](https://github.com/ndx-au/ops-man/issues/65) |
| [Ops Mon issues](https://github.com/ndx-au/ops-mon/issues) and [wiki](https://github.com/ndx-au/ops-mon/wiki), `map:ops-mon` | [59c5125](https://github.com/ndx-au/ops-mon/commit/59c51256a2e81fe79d57a451f734cfbf660c0076) | MIT, edition 2024. Preserve the bundled Crossterm license and patch provenance. | Linux and real macOS collector/viewer, Moshi and non-Linux packages, beta decision. [Mac](https://github.com/ndx-au/ops-mon/issues/42) · [Moshi](https://github.com/ndx-au/ops-mon/issues/33) · [Beta](https://github.com/ndx-au/ops-mon/issues/34) |

### Published asset anchors

GitHub release asset SHA-256 metadata, sampled from each alpha.3 release. These digests identify published fallback assets. A source tip and a release asset refer to different revisions. Verify the exact target-specific asset against its release manifest before using it as a rollback target. NDU had no published release in the inventory query.

| Release | Asset | SHA-256 |
| --- | --- | --- |
| [Sleepi alpha.3](https://github.com/ndx-au/sleepi/releases/tag/v0.1.0-alpha.3) | `sleepi-0.1.0-py3-none-any.whl` | `2657525d6e4de1561a75ecb0d0f7d893ab46130d5d793aa33cfccc27200f360b` |
| [Resource Cop alpha.3](https://github.com/ndx-au/resource-cop/releases/tag/v0.1.0-alpha.3) | `rcop-linux-x86_64` | `5f9c24aab557955c6072507c79d8949aaa81fe1846cf03e2fae564f2efb855c0` |
| [Ops Man alpha.3](https://github.com/ndx-au/ops-man/releases/tag/v0.1.0-alpha.3) | `ops-man-linux-x86_64` | `77af2e818d6a95e928b9b1538de5e2446031573b83d649c9f61ef8cff7ed8e50` |
| [Ops Mon alpha.3](https://github.com/ndx-au/ops-mon/releases/tag/v0.1.0-alpha.3) | `ops-mon-linux-x86_64` | `b30987996b6abea8982d445346cf94ff87f354aaf07a8c6b8b84f6dbd9287a7e` |

## Detached rehearsal

Run `python3 -B scripts/rehearse_workspace.py --scratch "$TMPDIR"` with a private scratch directory, the NDX Agent signing environment and stable Rust 1.97.1. The script verifies the selected compiler. It signs disposable Git fixtures, tests each with its standalone lock, imports each signed tree under its product prefix and compares the imported tree ID with the signed source, normalizes edition/license/Rust version inheritance and generates one resolver 3 lockfile. It tests each package and the complete workspace with locked offline Cargo. Detached rollback compares the signed anchor, exact Git tree and lock bytes, package set and clean checkout, then rebuilds the suite fixture. The Cargo target and all fixture repositories are removed on exit.

Run the same entry point with these controls. Each must return exit 1 and the indicated reason.

| Argument | Expected failure |
| --- | --- |
| `--control license` | `source license rejected` for the Apache-2.0 synthetic source |
| `--control path` | `product path rejected` for `../escaped` |
| `--control rollback` | `rollback anchor, tree, lock or package set differs` after substituting the integrated revision |

The fixtures exercise the import mechanics with dependency-free libraries and a synthetic suite root. Real manifest flattening, external dependency resolution, platform builds, binary installs and source-history preservation require separate verification. The four hypothetical imports in the fixture confer no licensing approval.

## Ordered import checklist

1. Obtain approval for the scope and exact product source tips. Verify signed commits, tags, current installable package digests and backup/restore anchors. Close the native Sleepi parity and rollback decision with the product owner before migration. Keep unresolved first-party provenance out of the import, in particular Resource Cop, and record MIT permissions and third-party notices with evidence.
2. Rehearse in a detached worktree. Preserve signed source history and tags in source archives and record a per-product source SHA and import commit. Keep issues and wikis on their owning repositories during rehearsal. Record redirects and issue/evidence mappings by full URL. Validate `map:sleepi`, `map:resource-cop`, `map:ops-man` and `map:ops-mon` each resolves to its own product roadmap. Preserve root scope for the suite.
3. Run standalone comparisons, flatten nested workspaces, and verify an independent package build/test/install for each product with explicit Cargo package targets. Reconcile package names, feature flags, lock changes, supported targets and any claimed lower MSRV. Commit the shared 1.97.1 toolchain pin only after testing it on the supported native target matrix. Use edition 2024, resolver 3, one Cargo.lock, strict lint and locked checks in CI and on workers.
4. Run local platform and packaged install/update/removal checks, rollback to a verified package, and repeat mixed-provider transport and lifecycle checks. Keep the installed executables, service identity and opt-in network behavior stable. Record separate evidence for Linux, macOS and each product's additionally supported platforms before release. Keep physical fleet, beta and release decisions assigned to their current issues until the operator signs off.
5. Obtain independent review of the import and comparison evidence, then explicit operator approval for canonical development cutover and publication. Retain the source archives and rollback anchors. Repository visibility and archival decisions are separate actions.
