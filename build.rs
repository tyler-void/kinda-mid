// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! With beat tracking (Cargo feature `beats`) on Linux, the binary needs Dawn's
//! `libwebgpu_dawn.so`, which ort-sys links as a shared library. The packages install it in
//! `<prefix>/lib/kinda-mid/` and the binary in `<prefix>/bin/`, so the binary carries a run path
//! to `$ORIGIN/../lib/kinda-mid`; `$ORIGIN` as well, for `cargo run` from `target/`, where ort
//! links the library beside the binary. Without one the binary does not start.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let beats = std::env::var_os("CARGO_FEATURE_BEATS").is_some();
    let linux = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux");
    if beats && linux {
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,$ORIGIN/../lib/kinda-mid:$ORIGIN");
    }
}
