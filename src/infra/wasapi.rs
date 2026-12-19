// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! Windows capture: WASAPI loopback of an output device, through cpal.
//!
//! Loopback records the mix an output device plays. Windows offers no per-application mix
//! that excludes several programs at once, so both capture modes record a whole device: the
//! Applications mode follows the default output, the Device mode the chosen one.

use super::transport::{self, AudioReader, CaptureWriter, StreamStatus, pcm_chunk};
use super::{CaptureControl, CaptureView, Command, DynError, PublicState};
use crate::domain::routing::{CaptureConfig, CaptureMode};
use crate::dsp::{AudioFormat, ChannelLayout, MAX_AUDIO_CHANNELS, SampleRate};
use crate::util::unpoison;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat};
use std::cmp::Ordering as CmpOrdering;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};

// How often the runtime looks for a failed stream between commands.
const TICK: Duration = Duration::from_millis(200);
// Enumerating endpoints reads every device's property store, so the list refreshes slowly.
const DEVICE_REFRESH: Duration = Duration::from_secs(2);
const RETRY_MIN: Duration = Duration::from_millis(250);
const RETRY_MAX: Duration = Duration::from_secs(8);

pub struct AudioBackend {
    commands: mpsc::Sender<Command>,
    thread: Option<thread::JoinHandle<()>>,
}

impl AudioBackend {
    pub fn start(config: CaptureConfig) -> io::Result<(Self, CaptureControl, AudioReader)> {
        let (writer, audio) = transport::channel();
        writer.publish_layout(ChannelLayout::STEREO);
        let (commands, receiver) = mpsc::channel();
        let public = Arc::new(PublicState::default());
        let control = CaptureControl {
            commands: commands.clone(),
            public: Arc::clone(&public),
        };
        let thread = thread::Builder::new()
            .name("kinda-mid-wasapi".into())
            .spawn(move || run(&receiver, config, writer, &public))?;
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
            error!("[wasapi] backend thread panicked");
        }
        info!("[wasapi] backend stopped");
    }
}

impl Drop for AudioBackend {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// The output device a configuration records.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Default,
    Named(Arc<str>),
}

impl Target {
    fn of(config: &CaptureConfig) -> Self {
        match (config.mode, &config.device) {
            (CaptureMode::Device, Some(name)) => Self::Named(Arc::clone(name)),
            _ => Self::Default,
        }
    }
}

struct Session {
    _stream: cpal::Stream,
    target: Target,
    /// The endpoint actually opened, so a default target can tell when Windows moves the default.
    device: Option<Arc<str>>,
    sample_rate: SampleRate,
    failed: Arc<AtomicBool>,
}

/// Whether a running session must be dropped and reopened: its target changed, or it follows the
/// default output and Windows' default is now another endpoint. cpal does not report a default
/// switch as a stream error; the old endpoint just goes on delivering (usually silence). A named
/// target ignores the default, and a session whose endpoint had no name is kept, since it could
/// never match and would reopen on every refresh.
fn must_reopen(
    opened: &Target,
    device: Option<&str>,
    target: &Target,
    default: Option<&str>,
) -> bool {
    if opened != target {
        return true;
    }
    match (target, device, default) {
        (Target::Default, Some(device), Some(default)) => !device.eq_ignore_ascii_case(default),
        _ => false,
    }
}

#[derive(Default)]
struct Endpoints {
    devices: Vec<Arc<str>>,
    default: Option<Arc<str>>,
    refreshed: Option<Instant>,
}

impl Endpoints {
    fn refresh(&mut self, host: &cpal::Host, now: Instant) -> bool {
        if self
            .refreshed
            .is_some_and(|at| now.duration_since(at) < DEVICE_REFRESH)
        {
            return false;
        }
        self.refreshed = Some(now);
        let mut devices: Vec<Arc<str>> = host
            .output_devices()
            .into_iter()
            .flatten()
            .filter_map(|device| device_name(&device))
            .collect();
        devices.sort_by(|a, b| caseless_cmp(a, b));
        devices.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let default = host
            .default_output_device()
            .and_then(|device| device_name(&device));
        let changed = devices != self.devices || default != self.default;
        self.devices = devices;
        self.default = default;
        changed
    }

    fn find(&self, name: &str) -> Option<&Arc<str>> {
        self.devices
            .iter()
            .find(|device| device.eq_ignore_ascii_case(name))
    }
}

fn run(
    commands: &mpsc::Receiver<Command>,
    mut config: CaptureConfig,
    writer: CaptureWriter,
    public: &PublicState,
) {
    let host = cpal::default_host();
    let writer = Arc::new(Mutex::new(writer));
    let mut endpoints = Endpoints::default();
    let mut session: Option<Session> = None;
    let mut retry_at: Option<Instant> = None;
    let mut retry_delay = RETRY_MIN;
    public.set_alive(true);
    info!("[wasapi] capturing through {}", host.id().name());

    loop {
        let now = Instant::now();
        let listed = endpoints.refresh(&host, now);
        let target = Target::of(&config);

        if session
            .as_ref()
            .is_some_and(|session| session.failed.load(Ordering::Acquire))
        {
            session = None;
            unpoison(writer.lock()).disconnect();
            retry_at.get_or_insert(now);
        }
        if session.as_ref().is_some_and(|session| {
            must_reopen(
                &session.target,
                session.device.as_deref(),
                &target,
                endpoints.default.as_deref(),
            )
        }) {
            session = None;
            retry_at = Some(now);
            retry_delay = RETRY_MIN;
        }
        // A device that comes back, or a new default, is worth trying at once.
        if session.is_none() && listed {
            retry_at = Some(now);
        }
        if session.is_none() && retry_at.is_none_or(|at| now >= at) {
            match open(&host, &target, &writer) {
                Ok(opened) => {
                    session = Some(opened);
                    retry_at = None;
                    retry_delay = RETRY_MIN;
                }
                Err(err) => {
                    if retry_delay == RETRY_MIN {
                        warn!("[wasapi] cannot capture {target:?}: {err}");
                    }
                    unpoison(writer.lock()).disconnect();
                    retry_at = Some(now + retry_delay);
                    retry_delay = retry_delay.saturating_mul(2).min(RETRY_MAX);
                }
            }
        }

        public.publish(view(&config, &endpoints, session.as_ref()));

        match commands.recv_timeout(TICK) {
            Ok(Command::Configure(next)) => config = next,
            Ok(Command::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }

    drop(session);
    unpoison(writer.lock()).set_status(StreamStatus::Stopped);
    public.set_alive(false);
}

fn view(config: &CaptureConfig, endpoints: &Endpoints, session: Option<&Session>) -> CaptureView {
    CaptureView {
        sample_rate: session.map(|session| session.sample_rate),
        applications: Vec::new(),
        devices: endpoints.devices.clone(),
        default_sink: endpoints.default.clone(),
        selected_device: config
            .device
            .as_deref()
            .and_then(|name| endpoints.find(name))
            .cloned(),
    }
}

fn open(
    host: &cpal::Host,
    target: &Target,
    writer: &Arc<Mutex<CaptureWriter>>,
) -> Result<Session, DynError> {
    let device = match target {
        Target::Default => host.default_output_device(),
        Target::Named(name) => host.output_devices()?.find(|device| {
            device_name(device).is_some_and(|found| found.eq_ignore_ascii_case(name))
        }),
    }
    .ok_or("no such output device")?;
    let opened = device_name(&device);
    let name = opened.clone().unwrap_or_else(|| "output".into());
    let supported = device.default_output_config()?;
    let device_channels = usize::from(supported.channels());
    let channels = device_channels.min(MAX_AUDIO_CHANNELS);
    let sample_rate = SampleRate::new(supported.sample_rate()).ok_or("unsupported sample rate")?;
    let sample_format = supported.sample_format();
    if !matches!(
        sample_format,
        SampleFormat::F32 | SampleFormat::I16 | SampleFormat::I32
    ) {
        return Err(format!("unsupported mix format {sample_format:?}").into());
    }
    if device_channels > MAX_AUDIO_CHANNELS {
        warn!("[wasapi] {name} has {device_channels} channels; metering the first {channels}");
    }

    {
        let mut writer = unpoison(writer.lock());
        writer.clear_format();
        writer.set_status(StreamStatus::Starting);
        // WAVEFORMATEXTENSIBLE orders channels as the fallback layout does: FL FR FC LFE BL BR SL SR.
        let format = writer.set_format(AudioFormat::fallback(channels, sample_rate));
        info!(
            "[wasapi] {name}: {sample_format:?} {} Hz, {} channel(s), generation {}",
            format.sample_rate().get(),
            format.channels(),
            format.generation
        );
    }

    let failed = Arc::new(AtomicBool::new(false));
    let mut tap = Tap {
        writer: Arc::clone(writer),
        device_channels,
        channels,
        scratch: Vec::new(),
    };
    let on_error = {
        let writer = Arc::clone(writer);
        let failed = Arc::clone(&failed);
        move |err: cpal::Error| match err.kind() {
            // A glitch: the timeline restarts instead of splicing across the gap.
            ErrorKind::Xrun => unpoison(writer.lock()).push_fault(0),
            _ => {
                if !failed.swap(true, Ordering::AcqRel) {
                    warn!("[wasapi] stream stopped: {err}");
                }
            }
        }
    };
    let stream = device.build_input_stream_raw(
        supported.config(),
        sample_format,
        move |data, _: &cpal::InputCallbackInfo| tap.process(data),
        on_error,
        None,
    )?;
    stream.play()?;
    {
        let mut writer = unpoison(writer.lock());
        writer.mark_reconnect();
        writer.set_status(StreamStatus::Streaming);
    }
    Ok(Session {
        _stream: stream,
        target: target.clone(),
        device: opened,
        sample_rate,
        failed,
    })
}

/// The capture callback: converts each WASAPI packet to interleaved f32 for the transport.
struct Tap {
    writer: Arc<Mutex<CaptureWriter>>,
    device_channels: usize,
    channels: usize,
    scratch: Vec<f32>,
}

impl Tap {
    fn process(&mut self, data: &cpal::Data) {
        let direct = if self.device_channels == self.channels {
            data.as_slice::<f32>()
        } else {
            None
        };
        let samples = match direct {
            Some(samples) => samples,
            None => {
                if !self.convert(data) {
                    return;
                }
                &self.scratch
            }
        };
        let bytes: &[u8] = bytemuck::cast_slice(samples);
        let Ok(size) = u32::try_from(bytes.len()) else {
            return;
        };
        let frame_bytes = self.channels * size_of::<f32>();
        if let Some(chunk) = pcm_chunk(bytes.len(), 0, size, frame_bytes) {
            unpoison(self.writer.lock()).push_pcm(bytes, &chunk);
        }
    }

    fn convert(&mut self, data: &cpal::Data) -> bool {
        let (from, keep, out) = (self.device_channels, self.channels, &mut self.scratch);
        if let Some(samples) = data.as_slice::<f32>() {
            keep_channels(samples, from, keep, |sample| sample, out);
        } else if let Some(samples) = data.as_slice::<i16>() {
            keep_channels(
                samples,
                from,
                keep,
                |sample| f32::from(sample) / 32_768.0,
                out,
            );
        } else if let Some(samples) = data.as_slice::<i32>() {
            let scale = |sample| (f64::from(sample) / 2_147_483_648.0) as f32;
            keep_channels(samples, from, keep, scale, out);
        } else {
            return false;
        }
        true
    }
}

// The first `keep` of every `from`-channel frame, as f32.
fn keep_channels<T: Copy>(
    samples: &[T],
    from: usize,
    keep: usize,
    scale: impl Fn(T) -> f32,
    out: &mut Vec<f32>,
) {
    out.clear();
    for frame in samples.chunks_exact(from) {
        out.extend(frame[..keep].iter().map(|sample| scale(*sample)));
    }
}

fn device_name(device: &cpal::Device) -> Option<Arc<str>> {
    device
        .description()
        .ok()
        .map(|description| Arc::from(description.name()))
}

fn caseless_cmp(a: &str, b: &str) -> CmpOrdering {
    let lower = |byte: u8| byte.to_ascii_lowercase();
    a.bytes().map(lower).cmp(b.bytes().map(lower))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_chosen_device_leaves_the_default_output() {
        let named = |mode, device: Option<&str>| CaptureConfig {
            mode,
            device: device.map(Arc::from),
            ..Default::default()
        };
        assert_eq!(
            Target::of(&named(CaptureMode::Applications, Some("Speakers"))),
            Target::Default
        );
        assert_eq!(
            Target::of(&named(CaptureMode::Device, None)),
            Target::Default
        );
        assert_eq!(
            Target::of(&named(CaptureMode::Device, Some("Speakers"))),
            Target::Named("Speakers".into())
        );
    }

    #[test]
    fn a_default_session_reopens_only_when_the_default_moves() {
        let default = Target::Default;
        let named = Target::Named("Speakers".into());
        // Applications mode, Windows switched speakers -> headphones: reopen on the new default.
        assert!(must_reopen(
            &default,
            Some("Speakers"),
            &default,
            Some("Headphones")
        ));
        // Same default (any case): keep the stream.
        assert!(!must_reopen(
            &default,
            Some("Speakers"),
            &default,
            Some("speakers")
        ));
        // A chosen device ignores the default moving.
        assert!(!must_reopen(
            &named,
            Some("Speakers"),
            &named,
            Some("Headphones")
        ));
        // No default listed right now, or an endpoint with no name: keep (no reopen loop).
        assert!(!must_reopen(&default, Some("Speakers"), &default, None));
        assert!(!must_reopen(&default, None, &default, Some("Headphones")));
        // A changed target always reopens.
        assert!(must_reopen(
            &default,
            Some("Speakers"),
            &named,
            Some("Speakers")
        ));
    }

    #[test]
    fn wide_and_integer_mixes_keep_the_first_channels_as_f32() {
        let mut out = vec![9.0];
        let samples = [16_384_i16, -32_768, 7, 0, 32_767, 9, 1];
        keep_channels(
            &samples,
            3,
            2,
            |sample| f32::from(sample) / 32_768.0,
            &mut out,
        );
        // The partial frame at the end is dropped, as is the third channel of each frame.
        assert_eq!(out, [0.5, -1.0, 0.0, 32_767.0 / 32_768.0]);
    }
}
