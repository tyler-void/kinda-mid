// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

//! Threaded PipeWire capture with ordered audio delivery.

mod graph;
mod policy;
mod runtime;
mod stream;

#[cfg(test)]
mod live_tests;

// The submodules reach the shared capture types through these imports.
#[cfg(test)]
use super::transport::CapturedSpan;
use super::transport::{self, AudioReader};
use super::{ApplicationView, CaptureControl, CaptureView, Command, DynError, PublicState};
use crate::domain::routing::CaptureConfig;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::thread;
use tracing::{error, info};

pub struct AudioBackend {
    commands: mpsc::Sender<Command>,
    thread: Option<thread::JoinHandle<()>>,
}

impl AudioBackend {
    pub fn start(config: CaptureConfig) -> io::Result<(Self, CaptureControl, AudioReader)> {
        Self::start_with_socket(config, None)
    }

    fn start_with_socket(
        config: CaptureConfig,
        socket: Option<PathBuf>,
    ) -> io::Result<(Self, CaptureControl, AudioReader)> {
        let (writer, audio) = transport::channel();
        let initial = policy::plan(&Default::default(), &config, None);
        writer.publish_layout(initial.stream.layout);
        let (commands, receiver) = mpsc::channel();
        let public = Arc::new(PublicState::default());
        let control = CaptureControl {
            commands: commands.clone(),
            public: Arc::clone(&public),
        };
        let thread = thread::Builder::new()
            .name("kinda-mid-pipewire".into())
            .spawn(move || runtime::run(receiver, config, writer, public, socket))?;

        Ok((
            Self {
                commands,
                thread: Some(thread),
            },
            control,
            audio,
        ))
    }

    pub fn shutdown(&mut self) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        let _ = self.commands.send(Command::Shutdown);
        if thread.join().is_err() {
            error!("[pipewire] backend thread panicked");
        }
        info!("[pipewire] backend stopped");
    }
}

impl Drop for AudioBackend {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn unavailable_socket_faults_and_stops_cleanly() {
        let runtime = tempfile::tempdir().unwrap();
        let (mut backend, control, mut audio) = AudioBackend::start_with_socket(
            CaptureConfig::default(),
            Some(runtime.path().join("missing")),
        )
        .unwrap();
        let (mut reset, mut seeded) = (false, false);
        live_tests::wait_for("the backend to fault and seed silence", || {
            audio.drain(Instant::now(), |span| match span {
                CapturedSpan::Reset => reset = true,
                CapturedSpan::Silence { format, .. } => seeded |= format.channels() == 8,
                CapturedSpan::Pcm { .. } => {}
            });
            (reset && seeded).then_some(())
        });
        assert!(!control.is_alive());
        backend.shutdown();
    }
}
