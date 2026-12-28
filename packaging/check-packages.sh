#!/usr/bin/env bash
# Checks what the built packages carry: the binary, and with --beats Dawn's library as a real
# file (not the symbolic link into ort-sys's cache that target/release has, which works only on
# the machine that built it) and every licence beat tracking brings in. Needs bsdtar.
#
#   packaging/check-packages.sh [--beats] PACKAGE.{tar.xz,deb,rpm}...
set -euo pipefail

beats=""
if [ "${1:-}" = --beats ]; then beats=1; shift; fi
[ $# -gt 0 ] || { echo "no packages given" >&2; exit 2; }
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

for package in "$@"; do
    archive="$package"
    if [[ "$package" == *.deb ]]; then
        rm -rf "$work/deb"; mkdir "$work/deb"
        bsdtar -xf "$package" -C "$work/deb"
        archive="$(find "$work/deb" -name 'data.tar*')"
    fi
    list="$(bsdtar -tvf "$archive")"
    fail() { echo "$(basename "$package"): $1" >&2; echo "$list" >&2; exit 1; }
    # $1: the end of the path, $2: the least size in bytes. Columns: mode, links, owner, group, size.
    has() {
        awk -v end="$1" -v least="$2" '
            index($0, end) && ($NF == end || substr($NF, length($NF) - length(end)) == "/" end) \
                && $1 ~ /^-/ && $5 >= least { found = 1 } END { exit !found }' <<< "$list" \
            || fail "no regular file $1 of at least $2 bytes"
    }
    has bin/kinda-mid 5000000
    if grep -E '^l' <<< "$list"; then fail "carries symbolic links"; fi
    if [ -n "$beats" ]; then
        has lib/kinda-mid/libwebgpu_dawn.so 10000000
        for license in beat_this_live-LICENSE.txt onnxruntime-LICENSE.txt \
            onnxruntime-ThirdPartyNotices.txt dawn-LICENSE.txt; do
            has "share/licenses/kinda-mid/$license" 500
        done
    fi
    echo "$(basename "$package"): as it should be"
done
