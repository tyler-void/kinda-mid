---
id: "01MABMN619P7DR304TV4JBZTPP"
kind: "decision"
summary: "beat tracking runs Live Zero on WebGPU via ort's webgpu feature, 256-frame window, hop 8; CPU only opt-in"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "tools/beat-export/"
  - "tools/beat-export/README.md"
rejected:
  - "CUDA: fastest (7-11 ms a pass) but pins the RTX 3060 and the CUDA runtime, with nothing for Windows without NVIDIA or for the iGPU; not now"
  - "the CPU EP by default: 2.25 cores at hop 8 is too much for a default; an opt-in fallback only"
  - "Microsoft's plugin EP loaded at runtime through ort's register_ep_library: what was measured, but a second binary to ship and keep in step with the core"
---

The owner's choice (2026-12-21) after Stage A (tools/beat-export/README.md, 'Stage A'; scripts stage_a_*.py, stage_a_run.sh). Measured on ONNX Runtime 1.32 with Microsoft's WebGPU plugin EP 0.6.0: every GPU path (RTX 3060 and UHD over WebGPU, 3060 over CUDA) picks exactly the CPU EP's beats and downbeats on three 30 s excerpts; WebGPU on the 3060 costs about 1% of the CPU paced at hop 4 or 8 with no late passes; the UHD runs live only at 256 frames, hop 8; the CPU fallback at 256/hop 8 takes 2.25 cores (14%). Chosen: WebGPU through ort's webgpu Cargo feature, i.e. pyke's ONNX Runtime 1.31 build from ort's download table (not the plugin that was measured, so Stage B step 1 checks its parity first), a 256-frame window, hop 8 by default and configurable. Choosing a GPU: neither ort's ep::WebGPU nor the plugin's device API picks the adapter; only VK_DRIVER_FILES kept a process off the 3060.
