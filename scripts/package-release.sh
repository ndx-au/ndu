#!/bin/sh
set -eu

out_dir=${1:-}
[ -n "$out_dir" ] || { printf 'usage: %s <output-dir>\n' "$0" >&2; exit 2; }
mkdir -p "$out_dir"

uname_s=$(uname -s)
uname_m=$(uname -m)
case "$uname_s" in
    Linux) os=linux ;;
    Darwin) os=darwin ;;
    *) printf 'Unsupported OS: %s\n' "$uname_s" >&2; exit 1 ;;
esac
case "$uname_m" in
    x86_64|amd64) arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    *) printf 'Unsupported arch: %s\n' "$uname_m" >&2; exit 1 ;;
esac
native_host="${os}-${arch}"

if [ -n "${NDU_PREBUILT_BIN:-}" ]; then
    native_bin=$NDU_PREBUILT_BIN
else
    cargo build --release
    target_dir=${CARGO_TARGET_DIR:-target}
    native_bin="$target_dir/release/ndx-dev-utils"
fi

[ -f "$native_bin" ] || { printf 'Missing binary: %s\n' "$native_bin" >&2; exit 1; }
cp "$native_bin" "$out_dir/ndx-dev-utils-$native_host"
chmod 755 "$out_dir/ndx-dev-utils-$native_host"

sums_file="$out_dir/SHA256SUMS"
: > "$sums_file"
manifest_targets=""

for host in linux-x86_64 linux-aarch64 darwin-x86_64 darwin-aarch64; do
    art="$out_dir/ndx-dev-utils-$host"
    if [ -f "$art" ]; then
        digest=$(sha256sum "$art" | awk '{print $1}')
        printf '%s  %s\n' "$digest" "ndx-dev-utils-$host" >> "$sums_file"
        status="built"
    else
        digest="0000000000000000000000000000000000000000000000000000000000000000"
        status="external-runner-required"
    fi
    entry=$(printf '"%s":{"asset":"ndx-dev-utils-%s","sha256":"sha256:%s","status":"%s"}' "$host" "$host" "$digest" "$status")
    if [ -z "$manifest_targets" ]; then
        manifest_targets=$entry
    else
        manifest_targets="$manifest_targets,$entry"
    fi
done

printf '{"schema":3,"publisher":"ndx-au/ndu","native_host":"%s","wsl2_target":"linux-x86_64","targets":{%s}}\n' \
    "$native_host" "$manifest_targets" > "$out_dir/packaging-manifest.json"
