---
id: "01MA74AVNB2EY0YVJY6PKDP29P"
kind: "decision"
summary: "whole-song Live Zero beats run on the GPU in three steps: mel in the project venv, passes on CUDA, picks back here"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "tools/beat-export/fullsong.py"
  - "tools/beat-export/.gitignore"
rejected:
  - "the CPU at one pass per frame: ~21 minutes per 4-minute song (106 ms a pass on 4 threads); kept as --cpu for machines without CUDA"
  - "onnxruntime-gpu in the project venv: it and the CPU onnxruntime both install the onnxruntime module, so one would shadow the other"
---

Measured 2026-12-19: 14.6 ms a pass on the RTX 3060 Laptop, so a 4-minute song takes ~3 minutes. The run step copies common.stream (common.py imports torch, absent from the CUDA environment); checked against the CPU picks of lzbeats.py on Life Is Good 60-90 s: 40 of 40 beats, F 1.0, zero timing difference. The CUDA environment lives at tools/beat-export/.venv-gpu (git-ignored), made with uv and onnxruntime-gpu[cuda,cudnn] plus numpy.
