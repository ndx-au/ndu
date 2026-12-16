# Installed Sleepi policy and runtime parity

Linux x86-64 verification used private homes, owner-scoped Unix sockets and a network namespace containing only loopback. The native Sleepi and Ops Man executables were copied from the verified offline installation used for the [provider retest](providers-retest.md) at NDU revision `4ab1f27`. The Sleepi runtime and installer sources were unchanged through `b9a5530`. The historical rehearsal scripts ran from Sleepi revision `0d60d0a` with Python 3.12.13 and offline wheels.

| Artifact | SHA-256 |
| --- | --- |
| Native Sleepi 0.1.0 | `534b4b053f379a99ca80eb8b7dd6da9238805aa4e84faecf41e49f83b0240fee` |
| Ops Man 0.1.0 | `c3bac1928c9250fd225227c2014e2fba6edb9feec29651a8e03661c3e378f304` |
| Sleepi Python wheel 0.1.0 | `e510960ce824f6b0620ce82cf41b84db6c790dfc1789183b33cf3208c5cb98ac` |

The rehearsal verified all 26 installed Python package files against `2bf28fc` and ran `pip check`. Install each runtime using the historical `scripts/install-user.sh` or `scripts/install-native.sh`. Use the installed `~/.local/bin/sleepi` for reads and actions.

## Offline policy and runtime status

| Case | Expected and observed |
| --- | --- |
| No selected config | Native `sleepi --check`, `sleepi status` and `sleepi summary` exited 1 and printed the missing config path. They created no config. |
| Configured, daemon absent, idle probe returns zero seconds | Both `sleepi --check` reports said `offline` and `defer`. Native included the explicit reason that an idle decision does not establish runtime state. Both status commands retained a non-wakeable unreachable row. |
| Native offline summary and Ops Man `services` | Summary retained the same unavailable service and an empty provider map. Ops Man exited 4 with an unavailable source, one unreachable row and disabled actions. |
| Daemon running, upstream confirmed absent | Both runtimes reported a fresh schema-1 asleep row with a daemon-instance identity. Native reported reachable with operator binding version 1. The PTY `sleepi tui` showed the unreachable row offline and an asleep row with wake available after startup. |
| Explicit wake and upstream health | Each runtime progressed to ready with one start and one upstream readiness request. The next policy check reported `live`. |
| Schema-1 operator response with an expired monotonic observation | Feed the captured native ready row back through the service's owner-scoped operator socket with `observed_ns` set to 1. Native status retained an unreachable row with the live freshness diagnostic, summary produced no provider, Ops Man retained the unreachable row and the policy check fell back to offline. |

The passive read window repeated check, status and, for native, summary and Ops Man services. State-file bytes, workload start count and upstream HTTP request count were unchanged. A no-daemon read created no state directory. Flipping the active policy report from offline to live, removing the configured row from the offline summary and comparing the explicit wake against the passive invariant each failed their respective assertions. [P25-S01](https://github.com/ndx-au/ndu/issues/157) [P25-S02](https://github.com/ndx-au/ndu/issues/158)

## Startup wait binding and rollback

From the historical Sleepi checkout, run the installed qualification harnesses with the inputs above.

```sh
python -B -m tests.p23_cancellation --native-bin "$NATIVE" --wheel-dir "$WHEELS" \
  --ops-man "$OPS_MAN" --work-dir "$TMPDIR/actions" --output "$TMPDIR/actions.json"
python -B -m tests.p22_rollback --native-bin "$NATIVE" --wheel-dir "$WHEELS" \
  --work-dir "$TMPDIR/rollback" --output "$TMPDIR/rollback.json"
```

Both runtimes held an eligible startup wait and supported cancellation through Ops Man. Both cancellation rounds kept durable state asleep, returned HTTP 503 and recorded zero starts. The valid follow-up reached ready and each runtime released all three reservations. Native rejected a retired daemon instance and incorrect wait generation without changing the pending wait. Ops Man refused to dispatch wake on stale, future, unavailable and unsupported freshness readings. The action harness's lost-cancellation control observed one forbidden start.

The installed Python → native → Python rehearsal ran a complete asleep → ready → asleep cycle at each step. Each cycle observed HTTP 503 → 200 → 503, one start, one stop and two closed listeners on shutdown. Native installation preserved the saved state bytes. Rollback restored the previous launcher and exact saved state while preserving six user files. The corrupt-snapshot control was rejected before the launcher or active state was changed. Physical platform and cutover acceptance remain on their owning gates.

## Passive fleet state transition

The same installation supplied meshd with SHA-256 `d176837589ead3d40219e6fa25fdb02001fcee6213c3b53d4dc6520b3e45d4a6`. Two installed `meshd run --persistent --listen lo=127.0.0.1:0 --tailnet-directory TEST_DIRECTORY` processes used separate owner scopes and a private loopback discovery directory. The origin ran the installed Sleepi daemon with a disposable service. The aggregate came from the native provider socket without fixture files.

The receiving broker supplied asleep, awake and asleep frames after one explicit wake and the subsequent idle timeout. Those frames contained only `age_ms`, `awake` and `asleep` for Sleepi. An installed origin `ops-man --mesh --json` displayed both fresh measured states. Stopping Sleepi removed its aggregate. With `sleepi --standalone`, the local status and summary still showed the reachable asleep service. The two-broker path omitted the aggregate across successive frames and the origin console showed Sleepi unavailable with null counts. The independent broker-reader run observed recovery after restarting first Sleepi and then the origin broker.

The receiving broker's one-shot console invocation initially returned an unavailable row while the independent subscriber had already seen the remote aggregate. The receiving viewer's fixture-only and stale-as-live controls and the installed NDU consent withdrawal remain open. [P26-S01](https://github.com/ndx-au/ndu/issues/159) [P26-S02](https://github.com/ndx-au/ndu/issues/160)
