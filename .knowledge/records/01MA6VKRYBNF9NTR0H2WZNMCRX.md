---
id: "01MA6VKRYBNF9NTR0H2WZNMCRX"
kind: "gotcha"
summary: "WASAPI via cpal does not report a default-output switch; Applications mode compares the opened endpoint with the default"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/infra/wasapi.rs"
supersedes: "01MA6QNM0GQWDMJS3Z7VSNHRQV"
---

Found 2026-12-19 (owner's bug report): switching Windows' default output between speakers and headphones kept kinda-mid capturing the old endpoint, which then delivers silence. The Windows-build record 01MA5B51RYYK510T3Y883G5QAM says cpal reports a default-device switch as a stream error and the runtime reopens; it does not. The loopback stream on the old endpoint just goes on.

So `Session` now keeps the name of the endpoint it opened (`device`), and `run()` asks `must_reopen` on every tick: a changed target reopens; a `Target::Default` session reopens when the refreshed default (`Endpoints::default`, re-read every `DEVICE_REFRESH`) names another endpoint (case-insensitively, as device names are matched elsewhere); a `Target::Named` session ignores the default. Two cases keep the session on purpose: no default listed at the moment, and an endpoint whose name could not be read, which would otherwise mismatch on every refresh and reopen in a loop.

(Supersedes 01MA6QNM0GQWDMJS3Z7VSNHRQV only to drop its Rust symbol reference, src/infra/wasapi.rs#must_reopen: enou v1 resolves symbols in TypeScript/JavaScript only, so it always read as dangling. Same text and paths.)
