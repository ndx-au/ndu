# Coordinated beta checklist

Use this checklist for NDU, Resource Cop, Sleepi, Ops Mon and Ops Man. Each product owner supplies an exact source revision, release tag, and an entry for each applicable target with an immutable artifact link, SHA-256 digest, evidence owner, status and reference. The checker treats unknown evidence as a stop and accepts a verified-private reference for independent review. A missing target or private evidence stays explicit in the record. Attach an access-controlled reference when an independent reviewer can inspect the evidence there.

Check these steps in order against the same candidate identity. The first failing step holds the candidate.

| Step | Evidence required | Accountable owner |
| --- | --- | --- |
| Candidate identity | Commit, tag, artifact, digest and evidence owner for every product and target | Each product release owner |
| Provenance and redaction | Licenses, contributor/import rights, notices, source-to-artifact linkage, manual dependencies, privacy/security and compatibility disposition | Each repository owner with the relevant reviewer |
| Sibling and suite qualification | Independent sibling verdicts for exact revisions, P00–P05 completion, and applicable P08 fleet evidence | Sibling phase reviewers and NDU release coordinator |
| Permission to stage | Dated permission covering exact candidate artifacts, approved audience and any visibility change needed for anonymous qualification | Repository and release owners for their own scopes |
| Anonymous and native checks | Public dependency and manual retrieval without credentials, independently prepared checksums, clean account install/upgrade/removal and applicable OS/architecture evidence | Native test operators, manual owners and independent reviewers |
| Rollback evidence | Last-good artifact and digest, failed state, restoration result, retry and preserved provider state | Test operator and release owner |
| Independent evidence review | Exact-revision reproduction and known-bad controls; current evidence at every applicable target | Reviewer independent of the implementation |
| Final release and visibility decisions | Dated separate decisions for release, visibility and any website pin change, tied to the exact candidate | Release owner, repository owner and website owner, respectively |

A change to source, tag, digest, dependencies or target scope requires refreshing the affected checks and approvals before the candidate proceeds. Any denial or unresolved exception holds the corresponding step. Use distinct references for source signatures, artifact digests and approval.

Keep protected alpha authorization and the historical release artifacts intact while staging a qualified candidate. Keep the previous verified release and manuals accessible for rollback. Verify each product's versioned manual and audience; Neon owns wiki changes. Reject a mismatched checksum or inaccessible dependency before activation. Preserve the last-good install after failed activation, and use the supported rollback command if a verified newer installation fails. Confirm the corrected input against its declared digest before retrying.

Promote the website bootstrap only through the approved reviewed release pipeline, using the verified published artifact. Any infrastructure or website deployment requires its own authorized pipeline, review and verified deployment conditions. This checklist just records evidence and decisions.

The [offline alpha inventory](../scripts/fixtures/beta-alpha-inventory.json) is a read-only baseline for the candidate audit. See the [suite manual](operator-manuals.md) and current sibling gates for [Resource Cop](https://github.com/ndx-au/resource-cop/issues/85), [Sleepi](https://github.com/ndx-au/sleepi/issues/96), [Ops Mon](https://github.com/ndx-au/ops-mon/issues/35), and [Ops Man](https://github.com/ndx-au/ops-man/issues/66).

Run `python3 -B scripts/test_beta_evidence.py ChecklistTests` to exercise the ordered checklist with a complete synthetic set, then the same set with missing digest, missing sibling verdict, denied staging decision and stale candidate approval. Those results apply to the checklist logic.

## Offline evidence

The historical inventory keeps a source revision, signature status, artifact manifest, and approval status separate. Its asset digests are read back from publisher release metadata. The observed source trees and package declarations support the license inventory. Attribution completeness, rights to import, redaction, dependency access and the release attestations remain product-owner decisions. The Resource Cop main package declares Apache-2.0 and had no root license file at the observed revision. NDU's historical installer was published by Ops Man. There was no NDU-owned alpha.3 artifact at the observed endpoint.

To replay the inventory and packaging checks from the suite checkout:

```sh
python3 -B scripts/beta_evidence.py inventory scripts/fixtures/beta-alpha-inventory.json
python3 -B scripts/test_beta_evidence.py InventoryTests PackageTests
```

The package rehearsal runs `scripts/package-release.sh` twice with the same pinned prebuilt fixture, separate empty output directories and clean process environments. It compares all artifact bytes, the packaging manifest and the checksums. The clean contexts and pinned data exercise the packaging and source-audit logic for the current host target. Candidate compilation, real anonymous source access and native account qualification require separate evidence on [P06-S06](https://github.com/ndx-au/ndu/issues/61).

## Offline lifecycle rehearsal

Run `python3 -B scripts/test_beta_evidence.py LifecycleTests` to exercise the supported Python fallback through normal CLI calls in disposable homes. Set `NDU_BETA_RUST_BIN` to the exact tested Rust updater binary to exercise that entry point too. On a Linux host that supports unprivileged namespaces, use `unshare -Urn --` before the Python command to run with an isolated network. The fixture provides local release metadata, artifacts and service-manager stubs.

The rehearsal seeds a regular pre-suite command file, a pre-suite symlink and a provider-owned configuration file. It cold-installs a synthetic alpha.1, then attempts a corrupt alpha.2 and checks that the active manifest and files still match alpha.1. The corrected alpha.2 input permits a retry. `ndx-dev-utils --rollback` selects the prior verified manifest and files. `ndx-dev-utils -rm` with explicit confirmation restores the pre-suite file/symlink and preserves provider data, all against the disposable fixture. The same check fails when the rollback command is omitted. A separate synthetic pending-member case refuses alpha access before a download or managed filesystem change.
