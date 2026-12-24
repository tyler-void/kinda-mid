#!/usr/bin/env bash
# Checks pyke's prebuilt ONNX Runtime files for one target, in ort-sys's cache, against the hashes
# pinned in packaging/ort-binaries.sha256: every pinned file present and matching, nothing else
# there. Run after a build that has the `beats` feature, so ort-sys has fetched them.
#
#   packaging/check-ort-binaries.sh TARGET [CACHE_DFBIN_DIR]
#
# CACHE_DFBIN_DIR defaults to ~/.cache/ort.pyke.io/dfbin (Windows: %LOCALAPPDATA%\ort.pyke.io\dfbin).
set -euo pipefail

target=$1
cache=${2:-"${XDG_CACHE_HOME:-$HOME/.cache}/ort.pyke.io/dfbin"}
list="$(cd "$(dirname "$0")" && pwd)/ort-binaries.sha256"

if [ ! -d "${cache}/${target}" ]; then
    echo "ort-sys has fetched nothing for ${target} into ${cache} (build with --features beats first)." >&2
    exit 1
fi

expected="$(grep -v '^#' "$list" | awk -v t="${target}/" 'index($2, t) == 1' | sort -k2)"
# Git Bash's sha256sum (Windows) marks binary mode with "<hash> *<path>"; the list uses two spaces.
actual="$(cd "$cache" && find "$target" -type f -print0 | sort -z | xargs -0 sha256sum \
    | sed -E 's/^([0-9a-f]{64}) [ *]/\1  /' | sort -k2)"

if [ -z "$expected" ]; then
    echo "No hashes are pinned for ${target} in ${list}. Found:" >&2
    echo "$actual" >&2
    exit 1
fi
if [ "$expected" != "$actual" ]; then
    echo "pyke's ONNX Runtime files for ${target} do not match ${list}." >&2
    diff <(echo "$expected") <(echo "$actual") >&2 || true
    exit 1
fi
echo "pyke's ONNX Runtime files for ${target} match their pinned hashes:"
echo "$actual"
