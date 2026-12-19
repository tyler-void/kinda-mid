---
id: "01MA7C1ANJYGTQFW6DBB0H9V4V"
kind: "decision"
summary: "PannedSparks: soft treble sparks on the lit surfaces, spread by the treble's pan; glints stay the default"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/sparks.rs"
  - "src/visuals/halo.rs"
  - "src/visuals/render/shaders/sparks.wgsl"
  - "src/visuals/render/shaders/halo.wgsl"
  - "src/visuals/stereo_bands.rs"
  - "src/visuals/spectrum/processor.rs"
  - "src/visuals/spectrum/state.rs"
  - "src/persistence/schema.rs"
  - "src/ui/config.rs"
rejected:
  - "placing sparks in the halo shader procedurally (per-pixel cells): cheap, but it cannot try again for a lit spot, so fewer sparks land on lit surfaces than the spec's count"
  - "taking the whole proto/desk-mode analysis commit for the stereo split: only stereo_bands.rs is needed, and the commit around it brings the analysis module and its library target"
---

Desk delta 2 (docs/design/desk-deltas.md). Main-window option `sparks`: Glints (0.1, default) or Soft (the config page's 'Treble' pick, shown with a lit backdrop).

- src/visuals/sparks.rs: the prototype's rules. Born at 480/s x treble x (area / 960x800) (about 120 alive on a 960x800 frame), at most 40 a frame; x around width x (0.5 + 0.42 x pan) scattered by 0.16 x width; y tried up to 10 times for a lit spot (body > 0.5) from a CPU copy of halo.wgsl's lava and light fields (a test keeps the PATHS and BLOBS tables equal to the shader's); life 0.25 s, sin^2; drift +-10 px/s sideways and 15-40 px/s up; peak alpha 0.7 x max(0.35, treble); sigma 1.3 px. Lengths in a 1440-px-tall window, scaled by its height.
- Drawn by a second pipeline in the halo pass (sparks.wgsl): instanced Gaussian discs added as light, over the backdrop and under every curve; halo.wgsl skips the glints (motion.w) when soft.
- The treble's pan: src/visuals/stereo_bands.rs (taken as a file from proto/desk-mode's analysis commit; the shared envelope module cherry-picked as 5f6a87f), fed with L/R by the spectrum processor at 0.1's band edges (250 Hz, 4 kHz) and carried in its snapshot; skipped below a 10 kHz sample rate.

Measured on real captures (the owner's config, lava): soft sparks render as soft discs on lit wax, none on the bare ground. H.264 at CRF 23 (libx264 medium, 20 s): demo 10.97 -> 7.87 Mbit/s (-28%), Flower 10.69 -> 8.72 (-18%) glints -> soft. PSNR at 3 Mbit/s went 36.0 -> 34.0 dB (demo) and 32.9 -> 37.0 (Flower): the takes are separate live recordings with the wax elsewhere, so PSNR across them is not a controlled comparison (the prototype's 46.0 -> 45.6 dB was a synthetic test on identical frames).
