# Review an incident

Start with fictional traces. Run these commands from a private working directory. Ops Man writes the capture to stdout only. Shell redirection creates or replaces a file, so choose an unused filename. Keep the file private even after redaction.

```sh
umask 077
ops-man events --fixture incident --json
ops-man events --fixture coincidence --json
ops-man events --fixture incident --export --json > review.json
ops-man events --replay review.json --id s1 --json
ops-man events --replay review.json --source sleepi --entity indexer --json
ops-man events --replay review.json --since-ms 1699999988000 --until-ms 1699999990000 --limit 2 --json
ops-man tui --replay review.json
```

A capture contains events only. Offline replay opens Events in the terminal and makes no live calls. **5** returns to Events. Use **/** and type `request-42` to find the two linked records. Press Enter to apply the filter, then Enter to inspect the selection. Arrows scroll detail. Esc returns to the list and Esc again clears the filter. Search by event ID, timestamp, source, entity, flag or evidence reference. Press **s** to sort by ID while retaining selection. An initial exact query is also available through the same source, entity, time and limit options on `tui`.

In the `incident` fixture, Resource Cop reports contention and Sleepi defers a wake. Both records carry `request-42` within one boot. A later restart has a two-record gap. The service reports recovery in a different boot. In `coincidence`, the pressure reading and idle transition merely share a timestamp. Neither trace proves that a process caused a stall.

## Read the evidence

- Use `ops-man events --samples 2 --export --json` to include changes seen by the running command. There is no shared history between invocations. Sleepi history is unsupported at the pinned revision. Its service state changes appear as local observations with `source=ops-man` and `kind=session`. Resource Cop history uses its offline journal, when available.
- Event times are Unix milliseconds. The two time bounds are inclusive and skip rows with no timestamp. Selection by `--id`, `--source` and `--entity` is exact. The result limit is applied last and accepts 1 through 1,128. Source reads are bounded separately as described in [the CLI contract](contracts.md#reading-events).
- A question mark in the event list means uncertain order. Inspect `flags` for missing clocks, clock skew, a change of boot, unknown boot, missing records or conflicting IDs. Local changes appear first, then provider history in reported order. The fictional incident traces interleave their streams by time, newest first. Compare on the original host and boot. Do not interpret display order across a reset as proof of continuity.
- The relationship field is `shared_id` for an explicit reference, `coincident` for equal observation times alone and `none` otherwise. References are evaluated before filtering and may point outside the selected window. Only the synthetic pair currently supplies a shared admission ID.

## Capture format and limits

An export is a [v1 JSON report](schema-v1.json) with command `events`, mode `replay`, `data.incident_version=1`, `data.scope="events_only"`, `data.read_only=true`, `data.sleepi_history` and `data.events`. No raw configuration, service inventory or resource snapshot is included. The collection time is frozen. Age is measured at capture. Fresh readings are marked stale and source actions removed. The outcome describes the original collection. Exit 3 can carry useful partial evidence.

The [capture projection](../src/capture.rs) retains event identity and clocks, sequence, gaps, relationships and selected state fields. It allows only fixed safe descriptions and action categories. It replaces unrecognised service names and nonstandard boot strings with capture-local labels. Standard boot UUIDs and timing data remain sensitive. A capture has no authenticity guarantee.

When a provider repeats an event ID within one boot, distinct retained observations carry the flag `id_conflict` and a positive `occurrence` number. Numbering happens before filtering and redaction, so a selection may start at 2. The same rule applies when a boot is unknown. Replay rejects captures with ambiguous repeated IDs. Re-export affected older captures from their original evidence if available.

Only regular local files up to 1 MiB and 1,128 events are accepted. A symlink, pipe, invalid document or incompatible major returns exit 2 with a structured error under `--json`. Use a smaller limit if the byte ceiling is exceeded. Replay cannot be combined with export, sampling, a live action or a fixture. It never falls back to a provider.

Run `python3 scripts/check_incidents.py "$OPS_MAN"` after building, using the [terminal test environment](terminal.md#reproduce-the-terminal-checks).
