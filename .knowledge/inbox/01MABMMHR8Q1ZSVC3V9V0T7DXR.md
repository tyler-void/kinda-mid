---
id: "01MABMMHR8Q1ZSVC3V9V0T7DXR"
kind: "decision"
summary: "each PipeWire session runs under pw_main_loop_run, entered throughout, so stream callbacks stay on the backend thread"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/infra/pipewire/runtime.rs"
  - "src/infra/pipewire/stream.rs"
  - "src/infra/pipewire/live_tests.rs"
rejected:
  - "hold the loop entered by hand (Loop::enter / leave / iterate_unguarded): the crate exposes them only as unsafe, and the crate forbids unsafe_code"
  - "make the writer and flags thread-safe (Arc<Mutex>, atomics) and let callbacks run on the data thread: safe, but keeps breaking the crate's same-thread contract for local listeners instead of restoring it"
---

CI (run 50734975831, PipeWire 1.0.5 on ubuntu-24.04) failed once with 'RefCell already mutably borrowed' at src/infra/pipewire/stream.rs (TapStream::sample_rate, called from reconcile). Cause, read in PipeWire's source: before 1.2, stream.c hands a non-RT stream's process to the main loop with pw_loop_invoke, and spa's loop_invoke runs the function at once in the calling thread whenever no thread has entered the loop (impl->thread == 0). The pipewire crate's Loop::iterate enters and leaves on every call, so between iterations, while the backend thread reconciled, process could run on PipeWire's data thread, both threads touching the capture writer's Rc<RefCell>: a data race, not only a panic. PipeWire 1.6 dispatches differently. Reproduced in a Ubuntu 24.04 container (PipeWire 1.0.5, 2 CPUs): 5 of 40 live runs panicked; 0 of 80 on the owner's 1.6.12. Fix: run_session runs the session with MainLoop::run (pw_main_loop_run enters once for the whole session), and a 20 ms timer source (TICK) does what used to follow each iteration: the fatal check, commands, reconcile. The data thread's calls are then queued and run on the backend thread. With it: 0 of 40 on 1.0.5. Test: in test builds every stream callback checks it runs on the thread that built its stream (stream.rs FOREIGN_CALLBACKS), and both live tests assert none did; without the fix it fails 10 of 20 runs on 1.0.5 (about half: the race is timing-bound), with it 0. Lost: the old 'ten consecutive iterate errors end the session' fallback (pw_main_loop_run only logs iterate errors); a lost server still ends the session through the core error. Matters beyond CI: kinda-mid supports PipeWire from 0.3.77, and Ubuntu 24.04 ships 1.0.5.
