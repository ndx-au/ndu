# Alpha.7 qualification

**HOLD** pending qualification. The release label applies to the suite. Workspace versions remain 0.2.0 for ndx-dev-utils and 0.1.0 for the viewers, Sleepi, Resource Cop and observation library. Keep the alpha.6 installer digests until a verified release exists.

The candidate includes the 55 commits on the M7 candidate line above origin/main at 1b2145d, four pressure-console commits through ef10dcd and the fallback integration at 7a24da4. The M7 line includes installer and provider lifecycle, network discovery, terminal and platform changes. Its hosted checks do not qualify this revision. The distribution manifest already changed after tagging alpha.6 to pin that release. Compare new work with d6e7612.

Retain standalone operation, legacy machine streams and older installs. Verify upgrades from alpha.4 and alpha.6, rollback and removal. Open qualifications include mixed versions, physical LAN and tailnet observations and native platform behavior. See [viewer policy](decisions/0005-passive-viewers.md).
