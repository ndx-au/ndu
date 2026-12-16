---
name: ndu-ux-trial
description: Run a first-use usability trial of an NDU release as a simulated operator, compare task outcomes with familiar tools, and document reproducible friction. Use for product evaluation before redesign or after UX changes.
---

# First-use operator trial

Choose a product, release and an everyday decision the user needs to make. Record the success condition before launching. Use a fresh evaluator with minimal context when delegation is available and authorized. Give them the task, executable or public install command, constraints and report destination. Keep implementation notes, the issue list, previous feedback and intended key sequence out of their brief. If the evaluator already knows the design, label the run a guided retest.

## Example task cards

- Ops Mon — You have a narrow split pane while a build runs. Is the workstation under pressure? What changed over the last three refreshes? Can you tell stale data from a healthy idle host? Use a controlled local profile for a second, unavailable source if possible.
- Ops Man — An expected service seems asleep. Determine whether the service, its provider or your access is the problem. Identify a safe next step without taking it.
- Resource Cop — A build just paused. Can you find evidence for the cause and separate current pressure from an earlier incident?
- Sleepi — Starting with a fresh home, find out what would run, what is awake and what happens on idle. Keep any daemon trial isolated.
- Installer — From outside a checkout, find the commands, tell whether a slow install is moving, decline optional setup and verify what changed.

## Trial

1. Use the requested shipped binary and record its version or release digest. Isolate HOME, configuration and runtime directories. Avoid the real service manager, personal profiles and network peers. Use a disposable environment for install or activation. Respect host scratch rules. Bound each session, quit normally, reap children and verify cleanup.
2. Start with the product alone. Record the first meaningful screen, expected next action, actual inputs and outcome. Try built-in help before public docs. Record where help became necessary. Stop after three unsuccessful approaches to the same decision. Never use source knowledge to turn a blocked trial into a pass.
3. For a TUI, use a real PTY and inspect rendered frames after refresh. Compare 80×24 with a narrow split or larger terminal. Try a resize, navigation, recovery and quit. Check units, age, focus, clipping, legibility and whether visible changes support a decision. Record sampled values and timestamps only when observed. Raw escape sequences or a passing key test cannot establish legibility.
4. Compare one shared task with a familiar alternative in the same terminal and conditions when available. Separate intentional scope differences from poor execution. Identify one useful thing to preserve. After the blind pass, consult product intent and reproduce consequential findings.
5. Write a sanitized report under docs/ux/ with release and platform, limitations, task outcome (unaided, assisted, blocked or untested), shortest reproduction, observed evidence, user consequence, and a check that would demonstrate improvement. Distinguish misleading results from inconvenience. Include a short screen excerpt where it explains a problem. Omit identifying hostnames, paths, process arguments and raw captures. Label the evaluator as simulated. Never invent human sentiment, timings or survey scores.

Return the highest-impact obstacle, a concrete next change and the task to repeat on the next candidate. Keep the original observations intact. Avoid fixing the product during its trial.
