# Remote Rust builds with NDU

Use an NDU candidate whose signed schema 3 release manifest includes `installer.ndu_command: true`. The candidate packaging descriptor advertises `ndu_command` only when its updater binary exposes the build command. Release assembly carries that capability into the signed installer field. The installer links `~/.local/bin/ndu` to the same verified binary as `ndx-dev-utils`. Rollback to an older candidate removes the managed alias. The historical updater command and its service options continue to work.

## Install the SSH client

Use Python 3.10 or newer, Git, OpenSSH and the [verified NDU Build client](https://github.com/ndx-au/ndu-build/blob/8ba04caf8a3bc743480568ddb2bb5565469e65d4/scripts/ndu-build-ssh) at revision `8ba04caf8a3bc743480568ddb2bb5565469e65d4`. Obtain it from the public NDU Build repository. In a verified clone of that repository, check the commit signature against the trusted NDX Agent signing identity and confirm the script digest before installing.

```sh
revision=8ba04caf8a3bc743480568ddb2bb5565469e65d4
git verify-commit "$revision"
git show "$revision:scripts/ndu-build-ssh" | shasum -a 256
# Expected e93521118ba0cfffae2d265e294ed1812e12edc0060fc53818b78ed8be7c562f
mkdir -p "$HOME/.local/bin"
git show "$revision:scripts/ndu-build-ssh" > "$HOME/.local/bin/ndu-build-ssh"
chmod 755 "$HOME/.local/bin/ndu-build-ssh"
```

Put that directory on your PATH. Choose a worker alias from your approved SSH configuration. Verify the host key against your operator's record. The worker uses noninteractive SSH authentication and receives no forwarded client agent, X11, or tunnels. The client expects the worker to provide the matching serve command and toolchain.

```sh
ndu build --help
ndu build check --worker "$APPROVED_BUILD_WORKER"
NDU_BUILD_WORKER="$APPROVED_BUILD_WORKER" ndu build test
ndu build release --worker "$APPROVED_BUILD_WORKER" \
  --include src/new.rs --artifact app --output ./app-remote
```

The explicit option overrides the environment. A missing alias stops the command. Build diagnostics go to stderr and the worker result goes to stdout. Exit 75 means the worker slot is occupied. Wait for the current job to finish and retry. Exit 124 means the worker timed out the job. Check the diagnostics before retrying. Choose a new output path if the requested artifact destination already exists.

Run from a Git checkout. The worker compiles trusted project code, including build scripts. The snapshot uses working copies of tracked files and explicitly included new, unignored files. The client filters known credential paths and build outputs. Review the outgoing source and includes for sensitive contents, since filename filtering cannot identify secrets embedded in ordinary source or configuration. The suite installer leaves the separately installed client and SSH configuration under your control.

## Choose an installer path

- **Private development source.** Use the authenticated GitHub CLI command in the [README](../README.md). It runs the development Python installer against published component artifacts.
- **Pinned Rust bootstrap.** Choose a published Rust installer artifact for your tag and platform and supply its trusted lowercase SHA-256 as `NDU_INSTALLER_SHA256`. If the artifact or digest is unavailable, check the tag, target and release access or use the development source path for its supported installer functions. Rust candidates with the signed command capability provide `ndu`.
- **Python alpha fallback.** Set `NDU_INSTALLER_MODE=python` for the pinned historical installer. The alpha path installs its original tools and updater.
