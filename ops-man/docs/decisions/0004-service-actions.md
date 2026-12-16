# Confirm service actions against local authority

Ops Man delegates only `wake ID` and `cancel ID` to the installed Sleepi client. The same single-use plan serves both interfaces. Sleepi alone owns admission and recovery. Resource Cop is never called from the action path.

A plan requires an unambiguous live local service with a fresh monotonic observation, a daemon instance and an explicit capability. The command and service ID are separate arguments. Before dispatch, Ops Man rechecks the ID, instance, capability, state and minimum awake interval. A transient Linux abstract socket binding prevents overlapping confirmations for the same user and service within one network namespace. No listener, persistent lock or message exchange is needed.

The [pinned Sleepi client](https://github.com/ndx-au/sleepi/blob/4ad68a3244da6ed8166d295cb6328a076e5dd56b/src/sleepi/operator.py) exposes `can_wake` but does not accept an expected daemon instance on the write. There is still a race between the final snapshot and Sleepi handling the command. A future conditional operation and idempotency key would allow end-to-end protection. Another explicit command is a new decision. A nonzero client exit can indicate a lost acknowledgement, so check service state and never automatically retry.

At this revision Sleepi reports `starting` even while awaiting capacity. Keep cancellation disabled for this contract. The simulator exercises a proposed explicit `waiting` state plus `can_cancel: true`. Require both before delegating cancellation. Never substitute stop or infer eligibility from a reason.

## Native action binding

A fresh schema-1 row with integer `operator_binding: 1` opts into a
conditional dispatch. Both the CLI and the terminal carry the same
confirmed target. A wake sends `--daemon-instance INSTANCE` with the
service ID. A cancellation adds `--wait-identity WAIT --wait-generation N`.
The native daemon checks the binding before mutating state. An unsupported
or malformed advertised capability disables actions while preserving
inspection. Native cancellation requires a structured, current wait.

Frozen Python rows without the capability continue to use the original
arguments and final snapshot check. The remaining legacy race is a daemon
or wait changing after that check. Dispatch failures remain indeterminate
when the result cannot be confirmed, followed by a passive read. Ops Man
does not retry with fewer arguments.
