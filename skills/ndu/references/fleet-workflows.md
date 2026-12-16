# Fleet workflows

## Select or configure hosts

The default profile is `${XDG_CONFIG_HOME:-$HOME/.config}/ndu/hosts.json`. A missing file means local-only collection. Configuration is an existing Ops Mon v1 JSON profile. To use a different set, pass the actual file with `ops-mon --sample-all --config FILE`. A named profile can be stored as `${XDG_CONFIG_HOME:-$HOME/.config}/ndu/profiles/NAME.json` and selected with that same flag. Names are user labels for files, not SSH aliases or a separate CLI option.

When asked to configure a fleet, obtain the intended existing SSH aliases from the operator or their chosen profile. Keep unrelated entries and SSH configuration intact. Preview the resulting profile before replacing an existing file, and validate it with `ops-mon --check --config FILE`. If host authentication fails, report the missing step. Keep SSH verification in place and never forward credentials to collect telemetry. Start with a structured sample. Launch the terminal UI only when desired.

Example, using an operator-approved alias named `dev`:

```json
{"version":1,"hosts":[{"id":"local","local":true},{"id":"dev","ssh":"dev"}]}
```

## Compare and monitor

For a comparison use the same scope and units and state when each sample was taken. Compare CPU percentages, available memory, used swap, disk capacity, I/O or memory pressure and network byte rates only where both hosts have current, comparable measurements. A missing reading or a CPU sample still warming up is not zero.

For a timed monitor, use the requested duration and interval. If none is given, collect three samples with five seconds between completed polls. Stop by a fixed deadline even when a host times out. Report the sample count, range, trend and failed polls. Avoid overlapping fleet sweeps. Use modest cadence for slow links. For a comparison of idle and busy windows, show what workload was present and do not equate a load spike with a cause.

## Investigate a symptom

| Concern | Useful starting observations | Interpretation |
| --- | --- | --- |
| Loud fans or heat | Compare CPU and recent workload changes. For a named host, gather passive restart counters or recent incident evidence when supported. If temperature is relevant, use an already available platform reader such as `sensors` on Linux. | NDU host telemetry does not measure fan speed. Correlation with repeated services or work is a lead. Avoid thermal conclusions from CPU alone. |
| Slow network | Compare `network_rx_bytes_per_sec` and `network_tx_bytes_per_sec` across a few fresh samples for the intended interface. Note reachability, partial polls and load on both ends if configured. | These are observed rates, not bandwidth or latency tests. Read-only interface counters such as `ip -s link` on Linux can supplement them. An active speed test needs its own scope. |
| Build contention | Compare local and configured worker pressure, memory availability, swap and I/O pressure. Use passive Resource Cop snapshot or history where supported and note known queued jobs. | Recommendation can be a smaller job count, a wait, or the preapproved SSH worker. Submission and any admission state change belong to the requested build, not a health check. |

An unconfigured Sleepi, an older Ops Mon without `--sample-all` and `--sample`, or an older Resource Cop without `snapshot` can coexist with a working Ops Man. If available, use Ops Man's passive history reader and report machine telemetry gaps. With no eligible structured tool, use only narrowly scoped read-only platform commands such as `uptime` or `vm_stat` on the known OS when this helps the diagnosis. Keep fallback evidence labeled and do not infer unobserved fleet health.

For fixes show the observed symptom, affected host and proposed action. Make only authorized changes and repeat the prior measurement at comparable load. Capture warnings, failures and a rollback point where applicable. Do not start or reconfigure services merely to fill the report.
