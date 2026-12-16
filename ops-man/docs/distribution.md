# Linux candidate guide

**Release on hold.** Check the [independent decision](https://github.com/ndx-au/ops-man/issues/41) and [public-beta sign-off](https://github.com/ndx-au/ops-man/issues/65) before deployment. A passing fixture benchmark cannot qualify live providers. The [compatibility matrix](contracts.md#measured-compatibility-and-remaining-gates) distinguishes pinned test revisions, isolated SSH measurements and the remaining live fleet checks. Operator documentation is maintained on the [Ops Man wiki](https://github.com/ndx-au/ops-man/wiki).

## Suite installation (NDU)

Suite-wide installation, updates, and `meshd` setup are owned by [ndx-au/ndu](https://github.com/ndx-au/ndu) (`install.sh` / `ndx-dev-utils`). See [ndx-dev-utils.md](ndx-dev-utils.md) and the [NDU install guide](https://github.com/ndx-au/ndu/blob/main/docs/ndx-dev-utils.md) for suite installs. Standalone installation and existing release candidate artifacts remain available below without requiring NDU or sibling checkouts.

## Choose a candidate

The package contains one native x86-64 GNU/Linux executable. The initial 0.1.0 build was tested with glibc 2.41, the dynamic loader and libgcc_s. Its highest required glibc symbol was 2.39. The library requirements can change between builds. If the loader reports an unsupported version, build from the same source revision on the target distribution. Other platforms are unqualified.

Use the [Linux candidate workflow](../.github/workflows/candidate.yml) for the intended revision or build locally with stable Rust, Cargo, Python 3.11+, Bash, GNU tar, gzip and coreutils. A local build uses the locked graph. Put the output in a new directory.

```sh
scripts/package.sh "$TMPDIR/candidate"
cd "$TMPDIR/candidate"
```

For a workflow build, unpack the downloaded artifact into an empty directory and enter it. Check the workflow run's revision. Get the archive and its checksum from a trusted build. The checksum detects damaged bytes and does not authenticate an unknown source.

## Install or upgrade

Use an ordinary account. Keep the existing binary until the candidate passes the checks below. Run the commands together in a shell with error handling enabled.

```sh
set -eu
archive=ops-man-0.1.0-x86_64-unknown-linux-gnu.tar.gz
sha256sum --check "$archive.sha256"
tar -xzf "$archive" ops-man
./ops-man --version
./ops-man capabilities --fixture demo --json
prefix="$HOME/.local"
mkdir -p "$prefix/bin"
install -m 0755 ops-man "$prefix/bin/ops-man.new"
mv -f "$prefix/bin/ops-man.new" "$prefix/bin/ops-man"
export PATH="$prefix/bin:$PATH"
ops-man doctor --json
ops-man tui --fixture demo
```

Press Enter to inspect the waiting service, Esc to return and q to quit. For the live read-only view use `ops-man tui` in an existing SSH session. It requires an interactive terminal of at least 80×24. See the [keyboard guide](terminal.md). The fixture path works without either client. Live inspection uses trusted provider commands on PATH. No Ops Man daemon or provider setup is required.

Use the same steps to replace the executable. Keep the previous verified archive and checksum for rollback. Existing sessions keep running the old binary until restarted. The installation leaves shell preferences, provider configurations, service state and operator exports untouched. To remove this user installation, quit the console and run `rm "$HOME/.local/bin/ops-man"`. Remove any PATH edit you made solely for Ops Man.

## Troubleshoot from JSON

Start with `ops-man doctor --json`. Exit 0 here means diagnostic collection succeeded. Inspect each source state and error. Run `ops-man status --json` for the operational outcome. [The JSON contract](contracts.md) covers commands, units and observation timestamps.

| Symptom | Safe next step |
| --- | --- |
| Exit 2 or unknown schema | Read `ops-man --help` and `ops-man version --json`. Accept schema major 1 only. Preserve any incompatible export and use a compatible reader. |
| Exit 3 or 4 | Partial or unavailable. Check client availability, permissions and existing configuration as the invoking user. Test `ops-man status --fixture partial --json` for a deterministic exit 3. Never treat missing values as zero. |
| Stale, future or historical observations | Check the observation time, host clock and source timestamps. Refresh with **r**. Check existing journal access or the freshness of an explicitly supplied snapshot. Avoid making an admission decision from history. |
| Timeout or repeated failure | Inspect one source with `services` or `resources`. Retry after backoff. Avoid application probes or daemon setup as a diagnostic. |
| Refused, failed or unknown action, exit 5 | Check the target and current state with `ops-man services --id indexer --json`. A lost acknowledgement can hide a successful action. Never resubmit automatically or stop a running service to cancel a wait. |
| Incident review | Keep exports private. On builds with `--replay` in help, inspect an existing export with `ops-man events --replay trace.json --json` offline. Check source, boot, gaps and ordering before comparing incidents. Overlap alone cannot establish cause. |
| Garbled display | Try `ops-man tui --ascii --no-color`. After an abrupt disconnect, reopen the session or restore the shell with `stty sane`. |

Keep machine names, secrets and raw operational telemetry out of issue reports. Use fictional IDs and fixture reproductions.

## Reproduce package checks

From the checkout on a Linux builder with user namespaces, bubblewrap, ldd, Python 3.11+ and pyte 0.8.2, run the following against a **locally built** artifact.

```sh
python3 scripts/check_package.py "$TMPDIR/candidate/ops-man-0.1.0-x86_64-unknown-linux-gnu.tar.gz"
python3 scripts/benchmark.py "$TMPDIR/candidate/ops-man"
```

The first check uses a private Linux namespace with only linked libraries, a disposable home and no provider or developer tools. It exercises a fresh installation, atomic replacement with the same candidate and removal. It rejects a damaged archive and changes to synthetic operator and provider files. It does not test migration from a previous release. The second check uses the extracted binary from the install steps. Its ten-minute fixture window is separate from [pinned provider qualification](https://github.com/ndx-au/ops-man/issues/39).

## Measure the pinned clients separately

Use the revisions in the [compatibility matrix](contracts.md#measured-compatibility-and-remaining-gates). Prepare a disposable virtual environment with Sleepi and pyte 0.8.2, an export of that revision including its tests, and a matching Resource Cop client. Provide absolute paths in VENV, SLEEPI_EXPORT, RCOP and OPS_MAN. Use a private temporary directory and a Linux user and network namespace. Only loopback is enabled.

```sh
export VENV SLEEPI_EXPORT RCOP OPS_MAN
python3 scripts/check_rcop_history.py "$OPS_MAN" "$RCOP"
PYTHONPATH="$SLEEPI_EXPORT" unshare -Urn sh -ec '
  ip link set lo up
  "$VENV/bin/python" scripts/qualify_sleepi.py "$OPS_MAN"
  "$VENV/bin/python" scripts/check_pinned.py "$OPS_MAN" "$RCOP"
'
```

The [pinned client check](../scripts/check_pinned.py) uses two disposable applications and one synthetic offline history record with one workload. It samples a 120×40 PTY over 60 seconds, alternating 100 service and workload keypresses. The frame measurement includes pyte decoding. Linux process counters cover the console plus its waited children, including the command log wrappers. Per-client CPU and peak RSS come from wait4. Those peaks can include the wrapper's fork footprint. These measurements exclude background daemon costs. The pinned [offline ring](https://github.com/ndx-au/resource-cop/blob/5b6b34cb1c9522c06599aeb0aae36d9882e986a8/crates/rcop-linux/src/history.rs#L11) holds at most 256 records. This smaller check cannot replace the 1,000-event benchmark or establish live lease passivity.

To measure the installed candidate through SSH, install `asyncssh==2.24.2` in the same disposable virtual environment. Use the checksum-verified executable extracted from the candidate archive.

```sh
PYTHONPATH="$SLEEPI_EXPORT" unshare -Urn sh -ec '
  ip link set lo up
  "$VENV/bin/python" scripts/check_pinned_ssh.py "$OPS_MAN" "$RCOP" --seconds 600
'
```

Set and export `RCOPD` to a matching pinned daemon, then append `--resource-copd "$RCOPD"` inside the namespace command to measure the passive snapshot path. The harness starts a disposable daemon with its governor disabled, compares lease counters before and after ten quiet seconds and the SSH window, and requires an injected lease mutation to fail the same comparison. It also reports both daemon costs separately for the quiet and active intervals. The offline path exercises history reads instead.

The SSH harness uses OpenSSH to connect to a temporary server on private loopback. It checks all four provider combinations and recovers from each stalled source before the timed window. Server-side process samples cover console CPU, resident memory, descriptors and direct children. Latency includes SSH and terminal parsing. Provider CPU and resident-memory peaks come from `wait4`, while sampled provider descriptor and child maxima may miss short-lived activity. Combined CPU includes the console and its waited descendants. SSH transport and background daemon costs are outside that total. The delayed-render and injected-write controls must fail their checks. A passing ten-minute window applies to the two disposable services on one Linux host, with either one offline history record or a live snapshot. The 100-service, 100-workload and 1,000-event fixture benchmark is a separate measurement. The recorded trials list both workloads, provider pins and measured costs. [Qualification evidence](pinned-r7-evidence.md)
