# Consolidated NDU prerelease artifacts

The Native suite artifacts workflow builds the five NDU products from one
workspace revision for Linux and macOS on x86-64 and ARM64. Its flat
`suite-release` artifact is assembled from all 20 native build artifacts.
Assembly requires all 36 executables and includes the shell entry point,
optional Python installer, release marker and SHA-256 inventory.

Download the flat bundle from the successful workflow run for the intended
revision. Verify `SHA256SUMS` and use the normal signed tag and GitHub draft
release process. Upload the complete bundle to one release in `ndx-au/ndu`
before publishing the draft. The marker `ndu-consolidated-v1.json` identifies
the asset layout. GitHub's authenticated per-asset SHA-256 values are checked
on download. An incomplete marked release fails before changing the active
installation.

The Rust updater and optional Python installer select all tools from the
same marked prerelease. They can resolve earlier, unmarked releases from
the original repositories during the transition. The authenticated shell
bootstrap prefers the newest marked alpha unless an explicit tag is
provided. The Rust installer also manages the opt-in mesh executable.

`scripts/test_dev_utils.py` exercises legacy selection, clean installation
of a marked release, upgrade from an unmarked release, rollback, and the
missing-asset control for both installer implementations. Its temporary
GitHub fixture denies access to all four legacy repositories during the
consolidated runs. This checks selection and installation logic with fixture
executables. Repeat clean install, upgrade and rollback against the actual
published bundle in a temporary home before promoting a release.
