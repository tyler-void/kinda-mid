#!/usr/bin/env bash
# One song, end to end: kinda-mid's own analysis (examples/analyze.rs), Live Zero beats over the
# whole song (tools/beat-export/fullsong.py), then the sections (sections.py). Output stays in
# media-src/sections/<name>/ (git-ignored): analysis files and renders are never committed.
#
#   .claude/skills/music-sections/scripts/run.sh SONG [--recording REC.mp4 [--crop W:H:X:Y]]
#
# Environment:
#   SETTINGS    a kinda-mid settings folder (holding settings.json). Default: a copy of
#               ~/.config/kinda-mid, taken now, so the live one is never opened.
#   OUT         output folder (default media-src/sections/<song file name without extension>)
#   GPU_PYTHON  a Python with onnxruntime-gpu[cuda,cudnn] and numpy for the beats (default
#               tools/beat-export/.venv-gpu/bin/python). Without it the beats run on the CPU,
#               about 7x slower (~20 min for a 4-minute song).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
cd "$root"
song=$(realpath "${1:?usage: run.sh SONG [--recording REC.mp4 [--crop W:H:X:Y]]}")
shift
name=$(basename "${song%.*}")
out=${OUT:-media-src/sections/$name}
mkdir -p "$out"
out=$(realpath "$out")
printf '%s\n' "$song" > "$out/song.txt"

if [[ -z ${SETTINGS:-} ]]; then
    SETTINGS="$out/settings/kinda-mid"
    mkdir -p "$SETTINGS"
    cp -r "$HOME/.config/kinda-mid/." "$SETTINGS/"
fi

echo "analysis (app DSP, settings: $SETTINGS)"
cargo build --release --locked --example analyze --quiet
ffmpeg -v error -y -i "$song" -vn -ac 2 -ar 48000 -f f32le "$out/audio.pcm"
target/release/examples/analyze "$out/audio.pcm" "$out/analysis" --settings "$SETTINGS"

if [[ ! -f $out/beats.json ]]; then
    echo "beats (Live Zero, whole song)"
    gpu=${GPU_PYTHON:-tools/beat-export/.venv-gpu/bin/python}
    cd tools/beat-export
    uv run -q python fullsong.py mel "$song" "$out/beats.mel.npy" 2>&1 | grep -v -i -e warn -e autocast || true
    if [[ -x $gpu || -x $root/$gpu ]]; then
        [[ -x $gpu ]] || gpu=$root/$gpu
        "$gpu" fullsong.py run "$out/beats.mel.npy" "$out/beats.act.npz"
    else
        echo "  no GPU Python at $gpu: running on the CPU"
        uv run -q python fullsong.py run "$out/beats.mel.npy" "$out/beats.act.npz" --cpu
    fi
    uv run -q python fullsong.py pick "$out/beats.act.npz" "$out/beats.json" 2>&1 | grep -v -i -e warn -e autocast || true
    cd "$root"
fi

echo "sections"
tools/beat-export/.venv/bin/python -I "$here/sections.py" "$out" "$@"
echo "-> $out/sections.md, $out/timeline.png"
