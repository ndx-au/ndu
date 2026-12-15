# 0003 · Package the opt-in Mesh daemon with NDU

NDU owns meshd distribution. A schema 3 NDU release manifest can include a separate versioned `meshd` component and a SHA-256 digest for each offered platform. A pinned Ed25519 key is required for manifests containing that component. The component is omitted from canonical bytes when absent, which preserves signatures on previous manifests. Sibling tool entries and the historical bootstrap remain compatible.

The updater stages the selected binary alongside the managed release, records its version and digest, and exposes it through the stable `~/.local/bin/meshd` link. Installation and upgrades never enable the daemon or initiate discovery. The owner's explicit enable operation uses that stable link in its user service. The configuration survives updates without a restart. A switch to a release without meshd is refused while the exact owned unit remains configured, so the owner can disable it first.

On removal the updater compares the installed unit with the exact generated content and verifies ownership and file type before disabling it. It preserves foreign or edited units and command files. Native persistence and teardown remain subject to separate platform qualification.
