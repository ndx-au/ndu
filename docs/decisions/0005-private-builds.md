# Operator-initiated builds

The hosted workflow matrix can start chargeable work on routine Git events. Public pull requests can also contain arbitrary build scripts. Preserve the recipes outside the workflow directory and keep execution disabled. Run reviewed commits on approved private hosts through SSH. Keep the launcher, permissions, worker inventory and evidence private.

A local hook catches accidental reintroduction in this clone. It cannot enforce policy on other clones or historical branches. Operators must check service state before publication. Missing private capacity blocks the affected job. Keep release qualification separate from routine builds. See the [operator guide](../private-builds.md) for the transition to NDU Build.
