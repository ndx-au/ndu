# Consolidated NDU prerelease artifacts

The [private launcher](private-builds.md) produces unsigned binaries only.
The [archived assembly recipe](archived-workflows/native-suite-artifacts.yml)
records the historical release requirements. Keep publication on hold until
approved private workers reproduce the complete bundle and its provenance.

The bundle requires all five products from one reviewed commit for Linux
and macOS on x86-64 and ARM64. It contains all 36 native executables,
the shell entry point, licenses, source attribution,
`ndu-consolidated-v1.json` and `SHA256SUMS`.

## Prepare and verify a release

Verify the source commit and build evidence for every target before
signing. Use Python 3.11 or later, OpenSSL 3 and GNU readelf on the signing
host. Keep the Ed25519 private key in the release custodian's protected
storage. The installer embeds the corresponding public key.

```sh
tag=v0.1.0-alpha.5
python3 -B scripts/sign-release.py sign "$candidate" "$signed" \
  --tag "$tag" --signing-key "$signing_key"
python3 -B scripts/sign-release.py verify "$signed" --tag "$tag"
```

Set `candidate` to the unpacked bundle directory, `signed` to a
new output directory and `signing_key` to the authorized private key's
path. Signing verifies the assembled files and writes a separate release
directory containing the signed `ndu-release-v1.json`, a versioned
`alpha.json` catalogue and a complete checksum inventory. The catalogue's
installer hashes match the per-target hashes in the signed manifest.
The Linux entries also record the greatest glibc symbol version required by
the executables for each architecture.

Create the signed tag on the verified source revision. Upload every file
from the signed directory to one GitHub draft release in `ndx-au/ndu`.
Compare the draft asset names and digests against the signed directory
before publishing. Publish the alpha as a prerelease. Verify the actual
public downloads before moving the default channel pointer.

```sh
python3 -B scripts/sign-release.py verify-public --tag "$tag"
```

Promote the release by copying the exact released `alpha.json` to
`distribution/alpha.json` on `main` through the repository's review
process. The mutable channel path selects the current tag. Each tagged
release carries its own copy of the catalogue for explicit version
selection.

## Rehearse anonymous installation

From a disposable home, fetch and run the bootstrap on a supported host
with curl, sh and a SHA-256 utility.

```sh
curl -fsSL https://raw.githubusercontent.com/ndx-au/ndu/main/install.sh |
  sh -s -- --version v0.1.0-alpha.5 --no-services
```

The bootstrap checks the selected installer against the catalogue's
host-specific hash before executing it. The native installer verifies the
release manifest with its pinned Ed25519 key, checks the downloaded
executables against that manifest and activates them together.

After promotion, repeat the clean installation without `--version`.
Exercise update using the installed `ndu` launcher. For migration coverage,
upgrade a disposable alpha.4 install through the new bootstrap. Confirm
its Sleepi state, working links and verified rollback remain available.
Record observed platforms separately from fixture and hosted build
coverage.
