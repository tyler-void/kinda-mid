// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

// A Windows release build is a GUI app: no console window opens beside the meters. Debug builds
// keep the console for their logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--beats-check") {
        return kinda_mid::beats_check(args.next().map(Into::into));
    }
    kinda_mid::run()
}
