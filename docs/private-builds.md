# Private builds

NDU uses operator-initiated SSH builds. Keep GitHub Actions disabled. Never register private workers with GitHub or send untrusted pull requests to them. Keep worker details, private keys, build logs and unsigned binaries outside the public checkout.

## Run a reviewed revision

The interim `ndu-private-build` launcher is an operator tool supplied privately. It requires a private inventory, pinned host keys and a list of reviewed commit IDs. Review every change, including build scripts and dependencies, before adding a full commit ID to that list. The launcher archives a committed revision. It excludes local edits and untracked files.

```sh
ndu-private-build status --platform all --json
ndu-private-build check --revision HEAD
ndu-private-build test --package rcop
ndu-private-build test --platform wsl2
ndu-private-build check --platform macos
ndu-private-build release --output "$HOME/ndu-artifacts-$(git rev-parse --short HEAD)"
```

Debian is the default. Select `--platform all` only for intentional parallel qualification. WSL2 tests Linux behaviour. Native Windows qualification requires a separate environment. A release build produces unsigned binaries. Signing, packaging, publication and deployment remain separate operations.

The default limit is three parallel Cargo jobs per worker and 1,800 seconds per job. Adjust with `--jobs` and `--timeout`. Use a new private directory for `--output`. Each platform records its result, diagnostics and any verified artifacts separately. Exit 75 indicates an occupied slot. Exit 124 indicates timeout. Resolve the cause before retrying on the selected worker. Never redirect a failed job to paid compute or the coordinator.

## Publication guard

Run `python3 -B scripts/check_runner_policy.py` at the repository root. Test it with `python3 -B scripts/test_runner_policy.py`. Install a reviewed copy of the policy script outside the checkout. Run that copy with `--pre-push` from the local Git pre-push hook with Git's original standard input. Preserve existing hooks. The guard checks outgoing commits and branch and tag tips. It permits deletions. Local hooks apply only to that clone.

Before publishing, make sure GitHub lists no enabled workflows and no pending jobs. Check again afterward. Other branches can still contain historical workflows. Keep their execution disabled.

The [archived definitions](archived-workflows/) preserve the previous test and packaging requirements. Their internal workflow references are historical. Never dispatch them. Retire the private launcher once [NDU Build](build-client.md) demonstrates equivalent platform selection, isolation, cancellation, diagnostics, artifact verification and failure handling.
