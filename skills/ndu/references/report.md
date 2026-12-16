# Health report

Render the following in Markdown. Replace every example prompt with actual evidence. Drop empty sections, optional columns and missing values. For sparse results, use short host-specific lines instead of a table with holes.

## NDU · Fleet health

**{Reporting count} of {configured count} hosts reporting · {time or observation window}**

{Lead with the most consequential observation, or say that no issue was observed within the available coverage.}

| Host | CPU | Memory used / total | Disk used | I/O pressure | Finding |
|---|---:|---:|---:|---:|---|
| {alias} | {%} | {GiB} | {% and mount} | {%} | {specific signal} |

For a single host, use its name and skip the fleet totals. Expand only relevant hosts with measurements, service state counts, admission decisions, and dated incidents. Attribute findings to their source. Keep historical events separate from current pressure. Report any material limitations in one coverage note, including unreachable hosts and missing commands. Never infer that the rest of the fleet is healthy from a partial sample.

## Useful commands

Give one to three supported, copyable shell snippets, each introduced by the question it answers. Use actual validated aliases and quote paths. For example, when local incident history is supported and relevant, show:

```sh
rcop incidents --history --last 10 --json
```

For a healthy host, a relevant observation command is sufficient. When no tool is available, show the applicable PATH or installation guidance instead.

## Recommendations

Only include this section for actionable findings. Order by likely benefit and urgency. For each item give the affected host, evidence, proposed next action, expected benefit and how to check it. Distinguish a hypothesis from a measured cause. If evidence is insufficient, suggest a discriminating observation before proposing a change.
