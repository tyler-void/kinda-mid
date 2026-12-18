// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! Settings reload without inotify: the watched folders are polled for changed files.

use crate::util::Notifier;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, thread};
use tracing::warn;

const POLL: Duration = Duration::from_millis(500);

// Each file's path, length and modification time: a save changes at least one of them.
type Fingerprint = Vec<(PathBuf, u64, Option<SystemTime>)>;

pub(super) fn start(dirs: [PathBuf; 2], changes: Notifier) {
    if let Err(err) = thread::Builder::new()
        .name("kinda-mid-settings-watch".into())
        .spawn(move || {
            let mut seen = fingerprint(&dirs);
            changes.notify();
            loop {
                thread::sleep(POLL);
                let now = fingerprint(&dirs);
                if now != seen {
                    seen = now;
                    changes.notify();
                }
            }
        })
    {
        warn!("[settings] failed to start watcher: {err}");
    }
}

fn fingerprint(dirs: &[PathBuf]) -> Fingerprint {
    let mut files: Fingerprint = dirs.iter().flat_map(|dir| entries(dir)).collect();
    files.sort();
    files
}

fn entries(dir: &Path) -> impl Iterator<Item = (PathBuf, u64, Option<SystemTime>)> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            // Follows links, so an edit to a linked file shows.
            let metadata = fs::metadata(entry.path()).ok()?;
            metadata
                .is_file()
                .then(|| (entry.path(), metadata.len(), metadata.modified().ok()))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_a_file_changes_the_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = [dir.path().to_owned(), dir.path().join("themes")];
        let empty = fingerprint(&dirs);
        fs::write(dir.path().join("settings.json"), "{}").unwrap();
        let written = fingerprint(&dirs);
        assert_ne!(empty, written);
        fs::write(dir.path().join("settings.json"), "{ }").unwrap();
        assert_ne!(written, fingerprint(&dirs));
    }
}
