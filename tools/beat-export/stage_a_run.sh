#!/usr/bin/env bash
# Stage A (2026-12-21), every measurement one after another (nothing else heavy alongside). JSON lines to
# results.jsonl; each GPU run sees only its own Vulkan driver, so the device is the one named.
set -uo pipefail
cd "$(dirname "$0")"
S=$PWD/results/stage_a
mkdir -p "$S"
OUT=$S/results.jsonl
WG=$PWD/.venv-webgpu/bin/python
CU=$PWD/.venv-gpu/bin/python
INTEL=/usr/share/vulkan/icd.d/intel_icd.json
NVIDIA=/usr/share/vulkan/icd.d/nvidia_icd.json
log() { echo "[$(date +%T)] $*"; }
run() { # label, command...
  local label=$1; shift
  log "$label"
  "$@" 2>> "$S/stderr.log" | tail -1 | sed "s/^{/{\"label\": \"$label\", /" >> "$OUT"
}

for L in 256 384 512; do
  run "cpu pass" $WG stage_a_bench.py cpu $L pass
  run "3060 webgpu pass" env VK_DRIVER_FILES=$NVIDIA $WG stage_a_bench.py webgpu-dgpu $L pass
  run "uhd webgpu pass" env VK_DRIVER_FILES=$INTEL $WG stage_a_bench.py webgpu-igpu $L pass
  run "3060 cuda pass" $CU stage_a_bench.py cuda $L pass
done
for L in 256 384 512; do
  for H in 4 8; do
    run "3060 webgpu paced" env VK_DRIVER_FILES=$NVIDIA $WG stage_a_bench.py webgpu-dgpu $L paced$H
    run "uhd webgpu paced" env VK_DRIVER_FILES=$INTEL $WG stage_a_bench.py webgpu-igpu $L paced$H
    run "3060 cuda paced" $CU stage_a_bench.py cuda $L paced$H
  done
done
run "cpu paced 5 min" $WG stage_a_bench.py cpu 256 paced8 --seconds 300
for L in 256 384 512; do
  run "cpu stream" $WG stage_a_bench.py cpu $L stream
  run "3060 webgpu stream" env VK_DRIVER_FILES=$NVIDIA $WG stage_a_bench.py webgpu-dgpu $L stream
  run "3060 cuda stream" $CU stage_a_bench.py cuda $L stream
  run "uhd webgpu stream" env VK_DRIVER_FILES=$INTEL $WG stage_a_bench.py webgpu-igpu $L stream
done
log "all done"
