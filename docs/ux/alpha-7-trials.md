# Alpha.7 physical qualification

**HOLD** for [P37-S03](https://github.com/ndx-au/ndu/issues/203). The original [candidate](https://github.com/ndx-au/ndu/pull/204) is `dea566bc997cd7e8756dadaeba5e23b674bcea74`. No four-participant cycle has been verified. A green synthetic control only checks the evidence reader.

## New private trial kits

Use a separate private directory per reviewed revision. Without `--candidate`, the verifier continues to require the original revision and inventory. For a later build, obtain the trusted pin separately from the evidence collector. Compare its revision and marker digest with the reviewed build record. An unsigned trial kit cannot be used as a release manifest.

The pin has exactly four fields. Set `schema` to `ndu-trial-v1`, `revision` to the full lowercase commit ID, `marker_sha256` to the lowercase SHA-256 of the exact marker bytes and `targets` to the distinct applicable host keys in `scripts/release_layout.py`. The private marker contains only `revision` and `assets`. Each asset key joins an executable name and a target with a hyphen. Its value is the lowercase SHA-256 of that executable. Include all nine executables for each declared target. A missing build excludes that target from the trial and leaves the release matrix incomplete.

Use the following commands for the new kit in place of the historical commands below. Keep the separate approvals, observations and review requirements in force. Run the compatibility command only in an isolated Linux x86-64 test environment.

```sh
umask 077
python3 -B scripts/qualify_alpha7.py --candidate "$PIN" --template > "$PRIVATE/trial.json"
python3 -B scripts/qualify_alpha7.py --candidate "$PIN" --evidence "$PRIVATE/trial.json" \
  --approved-limits "$PRIVATE/approved-limits.json" --marker "$SUITE/ndu-consolidated-v1.json"
python3 -B scripts/test_alpha7_compatibility.py --candidate "$PIN" "$SUITE" "$OLD"
```

## Compatibility decision

Keep the candidate's [#153](https://github.com/ndx-au/ndu/issues/153) distinction. A successful empty history query means the journal supplied no records. It cannot establish a healthy machine or authorize work. This changes the absent-file exit code from alpha.6. Callers relying on exit 1 to detect a missing file must inspect the JSON status before upgrading. Flag this explicitly in release notes and obtain maintainer review before release.

| Input on Linux x86-64 | Observed result |
| --- | --- |
| Absent journal in alpha.6 | Exit 1 with a JSON error |
| Absent or empty journal in alpha.7 | Exit 0, `no_recorded_data`, empty records |
| Same in alpha.7 agent mode | Exit 3 with a coverage gap |
| Corrupt journal in alpha.7 | Exit 1 with `corrupt` |

Use the extracted [hosted archive](https://github.com/ndx-au/ndu/actions/runs/49923531434/artifacts/17058885533) as SUITE and the published alpha.6 Linux x86-64 rcop file as OLD. On Linux with Python 3.11 or newer, set TMPDIR to a private job directory. The compatibility test verifies the pinned digests and runs copied binaries with an isolated home and a stub user scope launcher.

```sh
python3 -B scripts/test_alpha7_compatibility.py "$SUITE" "$OLD"
python3 -B scripts/test_qualify_alpha7.py
```

The sampled fallback preserved exit 7 under a 64 MiB cap and stopped a 48 MiB allocation under 16 MiB. Two delayed 32 MiB workers under a shared 56 MiB ceiling exited 137 whether the launcher waited or exited early. The isolated daemon answered after every case. This does not qualify native scope enforcement. Check `memory_guard` and [sampling limitations](../alpha-7.md#resource-cop-fallback) before attributing an OOM.

## Private preparation

Use only approved participants. Store the mapping of A through D to physical systems privately. Keep OS versions, native manager ownership, executable paths, interface choices, trial approvals, clocks, sampling windows, baseline policies and raw observations with that mapping. Keep them out of Git and public comments. The offline tool makes no connections or policy changes.

```sh
umask 077
python3 -B scripts/qualify_alpha7.py --template > "$PRIVATE/trial.json"
python3 -B scripts/qualify_alpha7.py --bin-dir "$HOME/.local/bin" > "$PRIVATE/digests.json"
```

Create the template once. Run the digest command separately on each participant. Put its nine hashes under that participant's `digests`. Use one of `linux-x86_64`, `linux-aarch64`, `darwin-x86_64`, `darwin-aarch64` for `target`. Check each readiness flag against the private record before marking it true. For native guards record what the platform actually supports, including degraded behavior. A missing check stays null. Never count multiple views of one machine as distinct participants.

Before a trial, agree on maximum CPU difference in percentage points, absolute memory difference in bytes and an exclusive freshness bound in milliseconds, at most 10,000 for the candidate's current-reading contract. Record the three fields `cpu_points`, `memory_bytes` and `age_ms` in a separate reviewer-approved JSON object before collection. Enter the same values under `limits`. Omission or mismatch of the approved file holds the result. Do not tune limits after observing results. Set `source` to `physical` only for actual approved observations.

## Trial order

1. Check the [known blockers](mesh-qualification.md) first. On macOS confirm that the installed candidate identifies the approved LAN and withdraws upon a network change. An unknown scope must remain disabled. Confirm both Linux and macOS inbound readiness under approved policies. Verify WSL reachability separately if present. A virtual-network reading alone does not establish physical coverage. Any live infrastructure change requires the authorized pipeline and restoration plan.
2. On each transport separately, verify [single-transport isolation](../ndx-dev-utils.md#isolate-a-discovery-transport) and repeat with normal broker ownership. Plain viewers read an existing permitted broker. Confirm they never start one, and that standalone and disabled modes produce zero mesh activity.
3. Each cycle includes all twelve paths. Record non-overlapping cycle bounds `start_ms` and `end_ms` in Unix milliseconds using synchronized clocks. A>B means observer A reads source B. Record `transport`, observer start time in `observed_at_ms` and elapsed `discovery_ms`, `connected_ms`, `first_ms` from the same start. Record application payload and interface byte deltas over the same window. Preserve a failed path with `failure` set to `connect_timeout` or `read_timeout` as applicable.
4. Record at least two fresh samples with increasing sequence, CPU percent and memory used in bytes, alongside independent same-window readings on the source. Exercise changing CPU and memory. Zero is a measurement. Null means unknown. Record consent withdrawal, expiry, restored consent, restart and recovery, shutdown and verified policy restoration for every cycle. Follow the approved restoration procedure even after interruption.
5. Keep failed cycles. Append consecutively numbered retries until the last ten cycles pass on each transport. A failed direction resets only that transport's streak. Unverified restoration requires resolution even after later success.

```sh
python3 -B scripts/qualify_alpha7.py --evidence "$PRIVATE/trial.json" \
  --approved-limits "$PRIVATE/approved-limits.json" --marker "$SUITE/ndu-consolidated-v1.json"
```

Exit 2 indicates invalid input, 1 means hold and 0 means ready for independent review. The reviewer must cross-check the roster, timestamps, native evidence, thresholds, interface counters and original records. The tool cannot authenticate self-reported observations. No result authorizes deployment, release signing, publication or promotion.
