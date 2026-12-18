// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

//! Audio capture: a platform backend feeding one ordered transport.
//!
//! The backend is PipeWire on Linux and WASAPI loopback on Windows. Both publish the same
//! [`CaptureView`] and deliver audio through the same [`AudioReader`].

mod transport;

#[cfg(target_os = "linux")]
pub mod pipewire;
#[cfg(target_os = "linux")]
pub use pipewire::AudioBackend;

#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
pub use wasapi::AudioBackend;

use crate::domain::routing::{CaptureConfig, StreamIdentity};
use crate::util::{Notifier, unpoison};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock, mpsc};

pub use transport::{AudioReader, CapturedSpan};

type DynError = Box<dyn std::error::Error + Send + Sync>;

#[cfg(test)]
pub(crate) fn test_audio_reader() -> AudioReader {
    transport::channel().1
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplicationView {
    pub identity: StreamIdentity,
    pub label: Arc<str>,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaptureView {
    pub sample_rate: Option<crate::dsp::SampleRate>,
    pub applications: Vec<ApplicationView>,
    pub devices: Vec<Arc<str>>,
    pub default_sink: Option<Arc<str>>,
    pub selected_device: Option<Arc<str>>,
}

enum Command {
    Configure(CaptureConfig),
    Shutdown,
}

#[derive(Default)]
struct PublicState {
    alive: AtomicBool,
    view: RwLock<Arc<CaptureView>>,
    changes: Notifier,
}

impl PublicState {
    fn set_alive(&self, alive: bool) {
        if self.alive.swap(alive, Ordering::AcqRel) != alive {
            self.changes.notify();
        }
    }

    fn publish(&self, view: CaptureView) {
        let mut current = unpoison(self.view.write());
        if **current != view {
            *current = Arc::new(view);
            self.changes.notify();
        }
    }

    fn view(&self) -> Arc<CaptureView> {
        unpoison(self.view.read()).clone()
    }
}

#[derive(Clone)]
pub struct CaptureControl {
    commands: mpsc::Sender<Command>,
    public: Arc<PublicState>,
}

impl CaptureControl {
    #[cfg(test)]
    #[cfg_attr(
        not(target_os = "linux"),
        allow(dead_code, reason = "the layer-shell UI tests")
    )]
    pub(crate) fn for_test() -> Self {
        Self {
            commands: mpsc::channel().0,
            public: Arc::default(),
        }
    }

    pub fn configure(&self, config: CaptureConfig) -> bool {
        self.commands.send(Command::Configure(config)).is_ok()
    }

    pub fn view(&self) -> Arc<CaptureView> {
        self.public.view()
    }

    pub fn is_alive(&self) -> bool {
        self.public.alive.load(Ordering::Acquire)
    }

    pub fn changes(&self) -> Notifier {
        self.public.changes.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publication_and_liveness_notify_only_on_change() {
        let state = PublicState::default();
        let notified = || state.changes.receiver().try_recv().is_ok();
        let initial = state.view();
        state.publish(CaptureView::default());
        assert!(Arc::ptr_eq(&initial, &state.view()));
        assert!(!notified());
        state.publish(CaptureView {
            default_sink: Some("sink".into()),
            ..Default::default()
        });
        let changed = state.view();
        assert!(!Arc::ptr_eq(&initial, &changed));
        assert!(notified());
        state.publish((*changed).clone());
        assert!(Arc::ptr_eq(&changed, &state.view()));
        for (alive, change) in [(true, true), (true, false), (false, true)] {
            state.set_alive(alive);
            assert_eq!(notified(), change);
        }
    }
}
