#!/bin/sh
# Public entry point. Run only once the shell has received the complete function.
ndx_install() (
    set -eu
    umask 077
    fail() { printf 'ndx-dev-utils: %s\n' "$*" >&2; exit 1; }
    cd /

    visibility=${NDU_REPO_VISIBILITY:-public}
    channel=${NDU_CHANNEL:-}
    requested_tag=${NDU_TAG:-${NDU_RELEASE_TAG:-}}
    value_for=
    quiet=0
    plain=0
    for arg do
        case "$value_for" in
            --channel) channel=$arg ;;
            --visibility) visibility=$arg ;;
            --version) requested_tag=$arg ;;
        esac
        if [ -n "$value_for" ]; then
            value_for=
        else
            case "$arg" in
                --channel|--visibility|--version|--manifest|--pinned-key|--validate-manifest|--skill-harness)
                    value_for=$arg ;;
                -q|--quiet) quiet=1 ;;
                --plain) plain=1 ;;
            esac
        fi
    done
    [ -z "$value_for" ] || fail "$value_for requires a value."
    if [ -z "$channel" ]; then
        case "$visibility" in private) channel=dev ;; *) channel=alpha ;; esac
    fi
    installer_mode=${NDU_INSTALLER_MODE:-rust}
    publisher=${NDU_INSTALLER_REPO:-ndx-au/ndu}
    tag=${requested_tag:-v0.1.0-alpha.4}

    log() {
        if [ "$quiet" = 0 ]; then
            printf 'ndx-dev-utils %s\n' "$*" >&2
        fi
    }

    log 'Detecting installation platform'
    uname_s=$(uname -s)
    uname_m=$(uname -m)
    case "$uname_s" in
        Linux) os=linux ;;
        Darwin) os=darwin ;;
        *) fail 'Requires Linux, WSL 2 or macOS on x86_64 or arm64' ;;
    esac
    case "$uname_m" in
        x86_64|amd64) arch=x86_64 ;;
        aarch64|arm64) arch=aarch64 ;;
        *) fail 'Requires Linux, WSL 2 or macOS on x86_64 or arm64' ;;
    esac
    host="${os}-${arch}"

    is_wsl2=0
    if [ "$os" = linux ]; then
        if [ -n "${WSL_DISTRO_NAME:-}" ] || [ -n "${WSL_INTEROP:-}" ]; then
            is_wsl2=1
        elif [ -r "${NDU_PROC_VERSION:-/proc/version}" ]; then
            if grep -qiE 'microsoft|wsl' "${NDU_PROC_VERSION:-/proc/version}" 2>/dev/null; then
                is_wsl2=1
            fi
        fi
    fi
    export NDU_TARGET_HOST="$host" NDU_WSL2="$is_wsl2"
    platform=$host
    [ "$is_wsl2" = 0 ] || platform="$host (WSL 2)"
    log "Detected $platform"

    verify_sha256() {
        log 'Verifying installer SHA-256'
        file=$1
        expected=$2
        actual=
        if command -v sha256sum >/dev/null 2>&1; then
            actual=$(sha256sum "$file" | awk '{print $1}')
        elif command -v shasum >/dev/null 2>&1; then
            actual=$(shasum -a 256 "$file" | awk '{print $1}')
        elif command -v openssl >/dev/null 2>&1; then
            actual=$(openssl dgst -sha256 "$file" | awk '{print $NF}')
        else
            fail 'No SHA-256 verification tool available (sha256sum, shasum, or openssl).'
        fi
        [ "$actual" = "$expected" ] || fail 'Installer checksum mismatch.'
    }

    transfer_status() {
        # Curl uses carriage returns for its real progress bar. Use the latest
        # complete percentage in a short bar that fits small terminals.
        elapsed=${2:-$(($(date +%s) - started))}
        LC_ALL=C awk -v elapsed="$elapsed" -v complete="$1" '
            BEGIN { RS = "\r" }
            match($0, /[0-9]+[.][0-9]+%[[:space:]]*$/) {
                percent = substr($0, RSTART, RLENGTH) + 0
                known = 1
            }
            END {
                if (complete == 1) { percent = 100; known = 1 }
                printf "\r\033[K  "
                if (known) {
                    fill = int(percent / 5)
                    printf "["
                    for (i = 0; i < 20; i++) printf "%s", (i < fill ? "#" : "-")
                    printf "] %5.1f%%  %ds", percent, elapsed
                } else {
                    offset = elapsed % 34
                    if (offset > 17) offset = 34 - offset
                    printf "["
                    for (i = 0; i < 20; i++)
                        printf "%s", (i >= offset && i < offset + 3 ? "=" : "-")
                    printf "] Downloading (size pending)  %ds", elapsed
                }
            }
        ' "$work/curl-progress" >&2
    }

    fetch_public() (
        url=$1
        dest=$2
        command -v curl >/dev/null 2>&1 || fail 'Install curl for public channel downloads.'
        case "$url" in
            https://*) protocols='=https' ;;
            http://*) protocols='=http,https' ;;
            *) fail 'Public download URLs must use HTTPS or HTTP.' ;;
        esac
        set -- --proto "$protocols" --proto-redir "$protocols" \
            --connect-timeout 10 --max-time 180 --retry 2 --retry-connrefused --retry-max-time 60 \
            --fail --show-error --location --output "$dest" -- "$url"
        if [ "$quiet" = 0 ] && [ "$plain" = 0 ] && [ -t 2 ] && [ "${TERM:-}" != dumb ]; then
            started=$(date +%s)
            : > "$work/curl-progress"
            transfer_status 0 0
            (
                while sleep 1; do
                    transfer_status 0
                done
            ) &
            status_pid=$!
            trap 'kill "$status_pid" 2>/dev/null || :; wait "$status_pid" 2>/dev/null || :' EXIT
            trap 'exit 1' HUP INT TERM
            if LC_ALL=C curl -q --progress-bar "$@" 2>"$work/curl-progress"; then
                result=0
            else
                result=$?
            fi
            kill "$status_pid" 2>/dev/null || :
            wait "$status_pid" 2>/dev/null || :
            trap - EXIT HUP INT TERM
            if [ "$result" = 0 ]; then
                transfer_status 1
                printf '\n' >&2
            else
                printf '\r\033[K' >&2
                awk 'match($0, /curl: \([0-9]+\)/) { print substr($0, RSTART) }' "$work/curl-progress" >&2
                fail "Failed to download $url"
            fi
        else
            curl -q --silent "$@" || fail "Failed to download $url"
        fi
    )

    valid_tag() {
        case "$1" in *[!0-9a-z.-]*) return 1 ;; esac
        printf '%s\n' "$1" |
            LC_ALL=C grep -qxE 'v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(alpha|beta)\.(0|[1-9][0-9]*))?'
    }

    catalogue_field() {
        # The publisher emits one field per line. Reject absent or repeated fields.
        LC_ALL=C awk -F '"' -v key="$1" '
            $2 == "schema" {
                if (++schema != 1 || $3 !~ /^[[:space:]]*:[[:space:]]*1,[[:space:]]*$/)
                    malformed = 1
            }
            $2 == key {
                if (++count != 1 || NF != 5 || $1 !~ /^[[:space:]]*$/ ||
                    $3 !~ /^[[:space:]]*:[[:space:]]*$/ || $5 !~ /^,?[[:space:]]*$/)
                    malformed = 1
                value = $4
            }
            END {
                if (malformed || schema != 1) exit 1
                if (!count) exit 2
                print value
            }
        ' "$work/catalogue"
    }

    if [ "$visibility" = private ]; then
        log "Checking GitHub access for $publisher"
        export GH_HOST=github.com GH_PROMPT_DISABLED=1
        command -v gh >/dev/null 2>&1 || fail 'Install GitHub CLI (gh), then run gh auth login.'
        gh api user >/dev/null 2>&1 || fail 'Sign in with gh auth login --hostname github.com.'
        state=$(gh api user/memberships/orgs/ndx-au --jq .state 2>/dev/null) ||
            fail 'Cannot verify ndx-au membership. Members can try gh auth refresh -h github.com -s read:org.'
        [ "$state" = active ] || fail 'Active ndx-au membership required.'
        if [ -z "$requested_tag" ] && [ "$publisher" = ndx-au/ndu ]; then
            consolidated=$(gh api 'repos/ndx-au/ndu/releases?per_page=100' --jq '
                [.[] | select(.draft == false)
                    | select([.assets[] | select(.state == "uploaded") | .name] | index("ndu-consolidated-v1.json"))
                    | .tag_name
                    | select(test("^v[0-9]+[.][0-9]+[.][0-9]+-alpha[.][0-9]+$"))]
                | sort_by(ltrimstr("v") | gsub("-alpha[.]"; ".") | split(".") | map(tonumber))
                | last // empty
            ') || fail 'Cannot inspect NDU releases. Check repository access.'
            [ -z "$consolidated" ] || tag=$consolidated
        fi
    elif [ "$visibility" != public ]; then
        fail "Unsupported repository visibility: $visibility"
    fi

    release_digest() {
        reported=$(gh api "repos/ndx-au/ndu/releases/tags/$1"             --jq ".assets[] | select(.name == \"$2\") | .digest") ||
            fail "No GitHub release digest for $2 at $1."
        case "$reported" in
            sha256:*) printf '%s\n' "${reported#sha256:}" ;;
            *) fail "No SHA-256 digest for $2 at $1." ;;
        esac
    }

    if [ "$installer_mode" = python ]; then
        python=
        for candidate in python3 python3.14 python3.13 python3.12 python3.11; do
            if "$candidate" -I -c 'import sys; sys.exit(sys.version_info < (3, 11))' 2>/dev/null; then
                python=$candidate
                break
            fi
        done
        if [ -z "$python" ] && command -v uv >/dev/null 2>&1; then
            python=$(uv python find '>=3.11' 2>/dev/null || true)
        fi
        [ -n "$python" ] || fail 'Install Python 3.11 or newer, then retry.'
        work=$(mktemp -d "${TMPDIR:-/tmp}/ndx-dev-utils.XXXXXXXX")
        trap 'rm -f "$work/installer" "$work/curl-progress"; rmdir "$work"' EXIT
        trap 'exit 1' HUP INT TERM
        py_repo=${NDU_PYTHON_REPO:-ndx-au/ndu}
        py_tag=${NDU_PYTHON_TAG:-$tag}
        py_sha=${NDU_PYTHON_SHA256:-}
        log "Downloading Python installer from $py_repo at $py_tag"
        if [ "$visibility" = private ] && [ "$py_tag" = v0.1.0-alpha.3 ] && [ "$py_repo" = ndx-au/ops-man ]; then
            gh release download v0.1.0-alpha.3 -R ndx-au/ops-man -p ndx-dev-utils -O "$work/installer"
            verify_sha256 "$work/installer" f46cc7855689996a322039de7cca695aaca3be40548df81afce0000012e98c60
        elif [ "$visibility" = private ]; then
            if [ -z "$py_sha" ] && [ "$py_repo" = ndx-au/ndu ]; then
                py_sha=$(release_digest "$py_tag" ndx-dev-utils) || exit 1
            fi
            [ -n "$py_sha" ] || fail 'Set NDU_PYTHON_SHA256 for a custom fallback publisher.'
            gh release download "$py_tag" -R "$py_repo" -p ndx-dev-utils -O "$work/installer"
            verify_sha256 "$work/installer" "$py_sha"
        else
            base=${NDU_RAW_BASE:-"https://raw.githubusercontent.com/$py_repo"}
            fetch_public "${base%/}/$py_tag/ndx-dev-utils" "$work/installer"
            verify_sha256 "$work/installer" "$py_sha"
        fi
        if [ "$visibility" = private ] && [ "$py_repo" = ndx-au/ndu ]; then
            export NDU_RELEASE_TAG="$py_tag"
        fi
        log 'Starting verified Python installer'
        "$python" -I "$work/installer" "$@"
        exit $?
    fi

    asset="ndx-dev-utils-$host"
    installer_sha=${NDU_INSTALLER_SHA256:-}
    work=$(mktemp -d "${TMPDIR:-/tmp}/ndx-dev-utils.XXXXXXXX")
    trap 'rm -f "$work/installer" "$work/catalogue" "$work/curl-progress"; rmdir "$work"' EXIT
    trap 'exit 1' HUP INT TERM

    public_channel=
    if [ "$visibility" = public ]; then
        case "$channel" in
            release|alpha) public_channel=alpha ;;
            beta|stable) public_channel=$channel ;;
            dev) ;;
            *) fail "Unsupported channel: $channel" ;;
        esac
    fi
    if [ -n "$public_channel" ]; then
        log "Selecting release from the $public_channel channel"
        tag=$requested_tag
        if [ -n "$tag" ]; then
            valid_tag "$tag" || fail 'Invalid public release tag.'
        fi
        if [ -z "$tag" ] || [ -z "$installer_sha" ]; then
            raw=${NDU_RAW_BASE:-"https://raw.githubusercontent.com/$publisher"}
            base=${NDU_RELEASE_BASE:-"https://github.com/$publisher/releases/download"}
            catalogue="${raw%/}/main/distribution/$public_channel.json"
            if [ -n "$tag" ]; then
                catalogue="${base%/}/$tag/$public_channel.json"
            fi
            log "Downloading $public_channel catalogue"
            fetch_public "${NDU_CATALOGUE_URL:-$catalogue}" "$work/catalogue"
            log 'Reading release catalogue'
            selected_tag=$(catalogue_field tag) || fail 'Invalid release catalogue tag.'
            valid_tag "$selected_tag" || fail 'Invalid public release tag in catalogue.'
            [ -z "$tag" ] || [ "$tag" = "$selected_tag" ] || fail 'Release catalogue tag mismatch.'
            tag=$selected_tag
            if [ -z "$installer_sha" ]; then
                installer_sha=$(catalogue_field "installer_sha256_$host") ||
                    fail "Invalid release catalogue digest for $host."
            fi
            if [ "$os" = linux ]; then
                if minimum=$(catalogue_field "minimum_glibc_$host"); then
                    installed=$(getconf GNU_LIBC_VERSION 2>/dev/null) || installed=
                    LC_ALL=C awk -v installed="${installed#glibc }" -v minimum="$minimum" '
                        BEGIN {
                            if (installed !~ /^[0-9]+\.[0-9]+(\.[0-9]+)?$/ ||
                                minimum !~ /^[0-9]+\.[0-9]+(\.[0-9]+)?$/) exit 1
                            split(installed, actual, ".")
                            split(minimum, needed, ".")
                            for (i = 1; i <= 3; i++) {
                                if (actual[i] + 0 > needed[i] + 0) exit 0
                                if (actual[i] + 0 < needed[i] + 0) exit 1
                            }
                        }
                    ' || fail "$tag for $host requires glibc $minimum or newer (found ${installed:-no glibc version}). Use a distribution with a supported glibc version."
                else
                    [ "$?" -eq 2 ] || fail "Invalid release catalogue glibc requirement for $host."
                fi
            fi
        fi
        case "$public_channel:$tag" in
            alpha:*-alpha.*|beta:*-beta.*) ;;
            stable:*) case "$tag" in *-*) fail 'Release tag does not match the stable channel.' ;; esac ;;
            *) fail "Release tag does not match the $public_channel channel." ;;
        esac
    fi
    if [ -z "$installer_sha" ] && [ "$channel" = dev ] && [ "$visibility" = private ] && [ "$publisher" = ndx-au/ndu ]; then
        installer_sha=$(release_digest "$tag" "$asset") || exit 1
    fi
    [ -n "$installer_sha" ] || fail 'NDU_INSTALLER_SHA256 is required for custom or public downloads.'
    case "$installer_sha" in
        *[!0-9a-f]*) fail 'NDU_INSTALLER_SHA256 must be a 64-character lowercase hexadecimal digest.' ;;
    esac
    [ "${#installer_sha}" = 64 ] ||
        fail 'NDU_INSTALLER_SHA256 must be a 64-character lowercase hexadecimal digest.'
    log "Selected $tag for $platform"
    log "Downloading $asset"
    if [ "$channel" = dev ] && [ "$visibility" = private ]; then
        gh release download "$tag" -R "$publisher" -p "$asset" -O "$work/installer" ||
            fail "Cannot obtain $asset from $publisher at $tag. Check the release tag, platform and repository access."
    elif [ "$channel" = dev ] && [ "$visibility" = public ]; then
        base=${NDU_RAW_BASE:-"https://raw.githubusercontent.com/$publisher"}
        fetch_public "${base%/}/$tag/$asset" "$work/installer"
    elif [ -n "$public_channel" ] || [ "$channel" = release ]; then
        base=${NDU_RELEASE_BASE:-"https://github.com/$publisher/releases/download"}
        fetch_public "${base%/}/$tag/$asset" "$work/installer"
    else
        fail "Unsupported channel: $channel"
    fi

    verify_sha256 "$work/installer" "$installer_sha"
    chmod 700 "$work/installer"
    if [ -n "$public_channel" ]; then
        export NDU_RELEASE_TAG="$tag" NDU_CHANNEL="$public_channel" NDU_REPO_VISIBILITY=public
        export NDU_OFFER_SKILLS="${NDU_OFFER_SKILLS:-1}"
    elif [ "$channel" = dev ] && [ "$visibility" = private ] && [ "$publisher" = ndx-au/ndu ]; then
        export NDU_RELEASE_TAG="$tag" NDU_CHANNEL="$channel" NDU_REPO_VISIBILITY="$visibility"
    fi
    log "Starting verified installer for $tag"
    "$work/installer" "$@"
)
ndx_install "$@"
