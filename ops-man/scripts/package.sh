#!/usr/bin/env bash
# Produce one native Linux candidate and its transport checksum.
set -euo pipefail
if [[ $# != 1 || -z $1 ]]; then
    echo 'Usage: scripts/package.sh OUTPUT_DIRECTORY' >&2
    exit 2
fi
mkdir -p -- "$1"
output=$(realpath -- "$1")
cd "$(dirname "$0")/.."
target=$(rustc -vV | awk '$1 == "host:" {print $2}')
[[ "$target" == x86_64-unknown-linux-gnu ]] || {
    echo 'Candidate packaging currently supports native x86_64-unknown-linux-gnu only.' >&2
    exit 2
}
target_dir="$(cargo metadata --locked --no-deps --format-version 1 |
    python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')"
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
archive="ops-man-$version-$target.tar.gz"
cargo build --release --locked --bin ops-man --target "$target"
stage=$(mktemp -d)
trap 'rm -f -- "$stage/ops-man"; rmdir -- "$stage"' EXIT
install -m 0755 "$target_dir/$target/release/ops-man" "$stage/ops-man"
tar -C "$stage" --mtime=@0 --owner=0 --group=0 --numeric-owner -cf - ops-man |
    gzip -n > "$output/$archive"
cd "$output"
sha256sum "$archive" > "$archive.sha256"
sha256sum --check "$archive.sha256"
