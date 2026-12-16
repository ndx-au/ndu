# NDU first-use trials

These are simulated operator sessions using real terminal applications. They measure whether an evaluator can reach a decision. They do not measure human satisfaction or estimate how often users run into each problem.

| Decision | Observation | What to try next |
| --- | --- | --- |
| [Is pressure getting worse?](ops-mon-trial.md) | Focus repeats the same six host readings. The operator must remember previous values. | Give focus a short trend and a way to identify likely contributors. Preserve the compact fleet overview. |
| [What does another monitor show?](comparison.md) | Process ranking and device context help attribute a spike. | Compare the same decision in the same pane after changing the view. |
| [Can another machine see my metrics?](mesh-trial.md) | The running service accepted a subscription but returned empty frames. | Prove live host-to-host delivery before simplifying the prompts. |
| [Can I trust this service state?](suite-trial.md) | An offline idle check described a service as active when its operator endpoint was unreachable. | Label the evidence source and separate reachability from idle decisions. |

The [performance checks](../../ops-mon/docs/performance.md) and [terminal checks](../../ops-mon/docs/clients.md) cover cost, key response and navigation. Repeat these task trials separately using the [project skill](../../.agents/skills/ndu-ux-trial/SKILL.md). Give a fresh evaluator the task before showing them this index.

The [M7 baseline](m7-baseline.md) replays the pinned alpha.6 release through its public commands with isolated homes, PTY captures and loopback controls.
