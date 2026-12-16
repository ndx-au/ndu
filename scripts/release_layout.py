"""Asset layout shared by native release assembly and signing."""

HOSTS = ("linux-x86_64", "linux-aarch64", "darwin-x86_64", "darwin-aarch64")
BUNDLES = {
    "ndu": ("ndx-dev-utils", "meshd"),
    "resource-cop": ("rcop", "resource-copd", "resource-cop-tray", "resource-cop-ui"),
    "ops-man": ("ops-man",),
    "ops-mon": ("ops-mon",),
    "sleepi": ("sleepi",),
}
SUPPORT_FILES = {
    "install.sh": "install.sh",
    "LICENSE": "LICENSE",
    "LICENSE-Crossterm": "vendor/crossterm/LICENSE",
    "THIRD-PARTY-NOTICES.md": "docs/release-notices.md",
    "SOURCE-ATTRIBUTION.md": "docs/native-workspace-import.md",
}
MARKER = "ndu-consolidated-v1.json"

RELEASE_ASSETS = set(SUPPORT_FILES) | {
    f"{binary}-{host}"
    for binaries in BUNDLES.values()
    for binary in binaries
    for host in HOSTS
}
