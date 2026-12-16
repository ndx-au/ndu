# Consolidated NDU prerelease artifacts

The Native suite artifacts workflow builds the five NDU products from one
workspace revision for Linux and macOS on x86-64 and ARM64. Its flat
`suite-release` artifact is assembled from all 20 native build artifacts.
Assembly requires all 36 executables and includes the shell entry point,
optional Python installer, first-party MIT and Crossterm notices, source
attribution, release marker and SHA-256 inventory.

Download the flat bundle from the successful workflow run for the intended
revision. Verify `SHA256SUMS` and use the normal signed tag and GitHub draft
release process. Upload the complete bundle to one release in `ndx-au/ndu`
before publishing the draft. The marker `ndu-consolidated-v1.json` identifies
the asset layout. GitHub's authenticated per-asset SHA-256 values are checked
on download. An incomplete marked release fails before changing the active
installation.

## First migration from alpha.4

Run the **new authenticated Rust bootstrap** from the consolidation source
after the consolidated prerelease is published. An installed alpha.4
updater still looks up product releases in their original repositories.
It does not understand the consolidated layout.

```sh
gh api --hostname github.com -H 'Accept: application/vnd.github.raw+json'   'repos/ndx-au/ndu/contents/install.sh?ref=main' | sh
```

The authenticated bootstrap selects the newest alpha containing the
consolidated release marker. Once selected, all executable downloads
for that invocation come from that release in NDU. If a newer release
appears while the bootstrap is running, it does not change the selection.
The Rust installer also maintains the `ndu` alias and the opt-in mesh
executable. Use that installer for the first full-suite migration.

Set `NDU_TAG` in the shell command's environment to choose a specific
published alpha. A marked release requires its complete set of assets.
An earlier, unmarked tag selects the historic installer, whose product
versions follow the historic resolver. A tag override does not override
downgrade protection. Use the installed Rust launcher's `--rollback`
command to restore the previous verified installer and product set
after a completed upgrade.

## Release rehearsal

`scripts/test_dev_utils.py` checks bootstrap selection and explicit tag
overrides. The installer matrix runs clean installation, upgrade from
an unmarked release, rollback and the missing-asset control for both
installer implementations. Its temporary GitHub fixture presents a
second, newer consolidated release alongside the bootstrap-selected tag
and denies access to the four original repositories during consolidation.

For the published rehearsal, create a disposable home and install the
actual alpha.4 artifacts with `NDU_TAG=v0.1.0-alpha.4` and `--no-services`.
Add a marker under Sleepi's user state, then run the new bootstrap from
the verified candidate with `--no-services`. Confirm that all product
publishers are `ndx-au/ndu` at one tag, verify the digests, and use
`ndx-dev-utils --rollback --no-services` to return to the original
installation. Check that the marker, original installed artifacts and
working links survive. This rehearsal needs the complete published
workspace bundle.
