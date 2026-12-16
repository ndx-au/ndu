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
    native_meshd=${NDU_PREBUILT_MESHD:-}
else
    cargo build --locked --release --bin ndx-dev-utils --bin meshd
    target_dir=${CARGO_TARGET_DIR:-target}
    native_bin="$target_dir/release/ndx-dev-utils"
    native_meshd="$target_dir/release/meshd"
fi

[ -f "$native_bin" ] || { printf 'Missing binary: %s\n' "$native_bin" >&2; exit 1; }
if [ -n "$native_meshd" ]; then
    [ -f "$native_meshd" ] || { printf 'Missing meshd binary: %s\n' "$native_meshd" >&2; exit 1; }
    cp "$native_meshd" "$out_dir/meshd-$native_host"
    chmod 755 "$out_dir/meshd-$native_host"
fi
cp "$native_bin" "$out_dir/ndx-dev-utils-$native_host"
chmod 755 "$out_dir/ndx-dev-utils-$native_host"

digest_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1"
    else
        shasum -a 256 "$1"
    fi
}

sums_file="$out_dir/SHA256SUMS"
: > "$sums_file"
manifest_targets=""
mesh_targets=""

for host in linux-x86_64 linux-aarch64 darwin-x86_64 darwin-aarch64; do
    art="$out_dir/ndx-dev-utils-$host"
    if [ -f "$art" ]; then
        digest=$(digest_file "$art" | awk '{print $1}')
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
    mesh_art="$out_dir/meshd-$host"
    if [ -f "$mesh_art" ]; then
        digest=$(digest_file "$mesh_art" | awk '{print $1}')
        printf '%s  %s\n' "$digest" "meshd-$host" >> "$sums_file"
        entry=$(printf '"%s":{"asset":"meshd-%s","sha256":"sha256:%s"}' "$host" "$host" "$digest")
        mesh_targets="${mesh_targets}${mesh_targets:+,}${entry}"
    fi
done

mesh_field=""
if [ -n "$mesh_targets" ]; then
    manifest_source="$(dirname "$0")/../Cargo.toml"
    mesh_version=$(sed -n '/^version = "/ { s/^version = "//; s/"$//; p; q; }' "$manifest_source")
    [ -n "$mesh_version" ] || { printf 'Missing meshd package version\n' >&2; exit 1; }
    mesh_field=$(printf ',"meshd":{"version":"%s","targets":{%s}}' "$mesh_version" "$mesh_targets")
fi

# The updater and the build command share one authenticated binary.
ndu_command=false
if "$out_dir/ndx-dev-utils-$native_host" build --help 2>/dev/null | grep -q '^usage: ndu build '; then
    ndu_command=true
fi

printf '{"schema":3,"ndu_command":%s,"publisher":"ndx-au/ndu","native_host":"%s","wsl2_target":"linux-x86_64","targets":{%s}%s}\n' \
    "$ndu_command" "$native_host" "$manifest_targets" "$mesh_field" > "$out_dir/packaging-manifest.json"
