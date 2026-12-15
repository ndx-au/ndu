#!/bin/sh
# Public entry point. Run only once the shell has received the complete function.
ndx_install() (
    set -eu
    umask 077
    fail() { printf 'ndx-dev-utils: %s\n' "$*" >&2; exit 1; }
    cd /
    export GH_HOST=github.com GH_PROMPT_DISABLED=1
    command -v gh >/dev/null || fail 'Install GitHub CLI (gh), then run gh auth login.'
    gh api user >/dev/null 2>&1 || fail 'Sign in with gh auth login --hostname github.com.'
    state=$(gh api user/memberships/orgs/ndx-au --jq .state 2>/dev/null) ||
        fail 'Cannot verify ndx-au membership. Members can try gh auth refresh -h github.com -s read:org.'
    [ "$state" = active ] || fail 'Active ndx-au membership required.'
    for repo in resource-cop sleepi ops-mon ops-man; do
        gh api "repos/ndx-au/$repo/releases?per_page=1" >/dev/null 2>&1 ||
            fail "Read access required for ndx-au/$repo."
    done

    python=
    for candidate in python3 python3.14 python3.13 python3.12 python3.11; do
        if "$candidate" -I -c 'import sys; sys.exit(sys.version_info < (3, 11))' 2>/dev/null; then
            python=$candidate
            break
        fi
    done
    if [ -z "$python" ] && command -v uv >/dev/null; then
        python=$(uv python find '>=3.11' 2>/dev/null || true)
    fi
    [ -n "$python" ] || fail 'Install Python 3.11 or newer with venv and pip, then retry.'
    work=$(mktemp -d "${TMPDIR:-/tmp}/ndx-dev-utils.XXXXXXXX")
    trap 'rm -f "$work/installer"; rmdir "$work"' EXIT
    trap 'exit 1' HUP INT TERM
    gh release download v0.1.0-alpha.3 -R ndx-au/ops-man -p ndx-dev-utils -O "$work/installer"
    "$python" -I -c 'import hashlib, sys
with open(sys.argv[1], "rb") as f:
    sys.exit(hashlib.file_digest(f, "sha256").hexdigest() != sys.argv[2])' \
        "$work/installer" f46cc7855689996a322039de7cca695aaca3be40548df81afce0000012e98c60 ||
        fail 'Installer checksum mismatch.'
    "$python" -I "$work/installer" "$@"
)
ndx_install "$@"
