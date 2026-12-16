# Local Sleepi controls

The console starts read-only. Use only on an authorized local service with a trusted Sleepi executable on PATH. The [M1 release gate](https://github.com/ndx-au/ops-man/issues/30) remains open.

## Preview in the CLI

Replace `indexer` with an exact service ID. These examples do not dispatch an action.

```sh
ops-man capabilities --json
ops-man services --id indexer --json
ops-man wake --id indexer --controls --json
```

Inspect `sources.sleepi.actions`, then the service's `can_wake` and `can_cancel` flags. Action IDs are 1–64 ASCII letters, digits, underscores, dots or hyphens and cannot start with a hyphen. The preview shows the verb, host, ID, state and consequence. Replace `wake` with `cancel` only for a confirmed capacity wait. Pinned Sleepi does not expose this permission.

**To dispatch**, add `--confirm` to the preview command. This starts a new operation against the named service. It previews and immediately rechecks the target in that invocation. It does not bind a separate earlier CLI preview. Unexpected changes between these two reads prevent dispatch.

## Confirm in the terminal

Run `ops-man tui --controls`, press **3**, select a service and press **Enter**. Press **w** to preview wake or **c** to preview wait cancellation. Review the local ID, state and consequence, then press **y** once. **Esc** backs out. Navigation, resizing or a refresh invalidates the confirmation. The status line shows the last result and UTC time. The inspector also shows error details. Replay stays read-only.

## Read the result

- Exit 0 includes `data.result` of `preview`, `accepted`, `queued`, `starting` or `ready`. An accepted request may still be waiting for capacity. A separate observation after dispatch supplies the state, not proof of causation.
- Exit 2 means an invalid command, including a missing target.
- Exit 5 with `outcome: refused` and `result: rejected` means no dispatch. Check freshness and eligibility. A `failed` result indicates an invocation failure or an observed failed start.
- Exit 5 with `outcome: indeterminate` and `result: unknown` means acknowledgement was lost or ambiguous. Ops Man rereads status once without retrying the operation. Check `data.observed_state` and use `ops-man services --id indexer --json` before deciding what to do. Do not automatically repeat the command.

## Qualification

[Sleepi 4ad68a3](https://github.com/ndx-au/sleepi/tree/4ad68a3244da6ed8166d295cb6328a076e5dd56b) ran with its disposable services and simulated admission provider. With capacity available, one confirmed wake started A once and A reached ready. Under pressure, A remained starting without a grant or a start. B stayed asleep. Cancellation was refused in both cases. [The decision](decisions/0004-service-actions.md) explains the remaining limitations.

After building, run `python3 scripts/check_actions.py "$OPS_MAN"` with pyte and jsonschema installed. It uses process fixtures and real PTYs. To rerun the upstream check, export the pinned Sleepi source including tests and install it into a disposable Python 3.12 venv. Set OPS_MAN, VENV and SLEEPI_EXPORT to absolute paths. Use private scratch storage and a Linux environment permitting user and network namespaces.

```sh
export OPS_MAN VENV
PYTHONPATH="$SLEEPI_EXPORT" unshare -Urn sh -ec '
  ip link set lo up
  exec "$VENV/bin/python" scripts/qualify_wake.py "$OPS_MAN"
'
```
