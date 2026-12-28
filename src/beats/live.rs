// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! Beat tracking on live audio: the thread that runs the model, and the handle the interface
//! feeds and asks.

use super::Position;
use super::clock::{Beat, BeatClock};
use super::mel::{FRAME_S, MELS, MelFrame, MelStream};
use super::model::{self, Model, REAL};
use super::pick::Picker;
use crate::dsp::AudioFormat;
use std::sync::mpsc::{
    Receiver, Sender, SyncSender, TryRecvError, TrySendError, channel, sync_channel,
};
use std::thread::JoinHandle;
use std::time::Instant;

/// Frames a pass: 160 ms, the slowest pace whose beats are the per-frame ones.
const HOP: usize = 8;
/// With this many frames waiting the thread has stalled, and one pass takes all of them.
const STALLED: usize = 4 * HOP;
/// After this much digital silence (frames) the model rests; it has nothing to hear.
const REST_FRAMES: usize = 50;
/// The logit given to frames it rests through: certainly no beat.
const NO_BEAT: f32 = -20.0;
/// Longer silence than this (s) starts the stream over, as it does the meters.
const MAX_SILENCE_S: u64 = 4;
/// Batches waiting for the thread; past this (seconds of them) it has stalled.
const QUEUE: usize = 512;
/// How quickly the stream's start follows the capture clock (share a batch), and the jump (s)
/// past which it is a new place on it rather than drift.
const DRIFT: f64 = 0.02;
const MAX_DRIFT_S: f64 = 0.05;

enum Message {
    /// Mono audio whose last sample was captured at `end`.
    Audio {
        mono: Vec<f32>,
        rate: u32,
        end: f64,
    },
    Reset,
}

enum Event {
    Status(Status),
    Beat(Beat),
}

#[derive(Debug, Clone, PartialEq)]
enum Status {
    Starting,
    Downloading,
    Running,
    Failed(String),
}

/// Where one stretch of audio is on its way through: samples to frames to beats.
struct Stream {
    rate: u32,
    mel: MelStream,
    samples: u64,
    // When the first sample was captured; the audio's own length sets the rest.
    start: Option<f64>,
    frames: Vec<MelFrame>,
    quiet: usize,
    picker: Picker,
}

impl Stream {
    fn new(rate: u32) -> Self {
        Self {
            rate,
            mel: MelStream::new(rate),
            samples: 0,
            start: None,
            frames: Vec::new(),
            quiet: 0,
            picker: Picker::default(),
        }
    }

    fn push(&mut self, mono: &[f32], end: f64) {
        self.samples += mono.len() as u64;
        let start = end - self.samples as f64 / f64::from(self.rate);
        self.start = Some(match self.start {
            Some(held) if (start - held).abs() <= MAX_DRIFT_S => held + (start - held) * DRIFT,
            _ => start,
        });
        let frames = &mut self.frames;
        self.mel.push(mono, |frame| frames.push(*frame));
    }

    /// Runs the model over what is waiting, a hop at a time.
    fn pass(
        &mut self,
        model: &mut impl FnMut(&[MelFrame], bool, &mut dyn FnMut(f32, f32)) -> Result<(), String>,
        mut beat: impl FnMut(Beat),
    ) -> Result<(), String> {
        while self.frames.len() >= HOP {
            let take = match self.frames.len() {
                waiting if waiting >= STALLED => waiting.min(REAL),
                _ => HOP,
            };
            let frames = &self.frames[..take];
            for frame in frames {
                self.quiet = if *frame == [0.0; MELS] {
                    self.quiet + 1
                } else {
                    0
                };
            }
            let start = self.start.unwrap_or_default();
            let picker = &mut self.picker;
            let mut hear = |beat_logit, downbeat_logit| {
                if let Some(pick) = picker.push(beat_logit, downbeat_logit) {
                    beat(Beat {
                        time: start + pick.frame as f64 * FRAME_S,
                        confidence: pick.confidence,
                        downbeat: pick.downbeat,
                    });
                }
            };
            let rest = self.quiet >= REST_FRAMES;
            model(frames, rest, &mut hear)?;
            if rest {
                (0..take).for_each(|_| hear(NO_BEAT, NO_BEAT));
            }
            self.frames.drain(..take);
        }
        Ok(())
    }
}

/// The thread: waits for audio, runs a pass for each hop of it, and reports the beats. It ends
/// when the interface drops its end.
fn listen(audio: &Receiver<Message>, events: &Sender<Event>) -> Result<(), String> {
    let status = |status| events.send(Event::Status(status)).ok();
    let bytes = model::fetch(|| {
        status(Status::Downloading);
    })?;
    let mut model = Model::new(&bytes)?;
    drop(bytes);
    tracing::info!("[beats] tracking on {}", ort::info());
    status(Status::Running);
    let mut stream: Option<Stream> = None;
    while let Ok(first) = audio.recv() {
        let mut next = Some(first);
        while let Some(message) = next {
            match message {
                Message::Reset => stream = None,
                Message::Audio { mono, rate, end } => {
                    let stream = match &mut stream {
                        Some(stream) if stream.rate == rate => stream,
                        other => other.insert(Stream::new(rate)),
                    };
                    stream.push(&mono, end);
                }
            }
            next = match audio.try_recv() {
                Ok(message) => Some(message),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return Ok(()),
            };
        }
        let Some(stream) = &mut stream else { continue };
        stream.pass(
            &mut |frames, rest, hear| {
                if rest {
                    model.slide(frames);
                    return Ok(());
                }
                let began = Instant::now();
                model.run(frames, hear)?;
                let took = began.elapsed().as_secs_f32() * 1000.0;
                tracing::trace!("[beats] {} frames in {took:.1} ms", frames.len());
                Ok(())
            },
            |beat| {
                events.send(Event::Beat(beat)).ok();
            },
        )?;
    }
    Ok(())
}

struct Worker {
    audio: Option<SyncSender<Message>>,
    events: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn start() -> Self {
        let (audio, incoming) = sync_channel(QUEUE);
        let (outgoing, events) = channel();
        let failed = outgoing.clone();
        let thread = std::thread::Builder::new()
            .name("beats".into())
            .spawn(move || {
                if let Err(error) = listen(&incoming, &outgoing) {
                    tracing::error!("[beats] off: {error}");
                    outgoing.send(Event::Status(Status::Failed(error))).ok();
                }
            })
            .map_err(|error| {
                let status = Status::Failed(format!("no thread: {error}"));
                failed.send(Event::Status(status)).ok();
            })
            .ok();
        Self {
            audio: Some(audio),
            events,
            thread,
        }
    }

    /// Ends the thread; `wait` for it once it runs, which takes at most one pass. While it is
    /// still starting (perhaps downloading) it is left to finish by itself.
    fn stop(&mut self, wait: bool) {
        self.audio = None;
        if let Some(thread) = self.thread.take().filter(|_| wait) {
            thread.join().ok();
        }
    }
}

/// The interface's end: audio goes in as it is captured, and the predicted beats come out.
pub(crate) struct Beats {
    worker: Option<Worker>,
    status: Status,
    clock: BeatClock,
    // Every time here counts from this.
    epoch: Instant,
    offset: f64,
    // Audio since the last stamp, mixed to mono.
    mono: Vec<f32>,
    rate: u32,
    // The thread missed a batch: what comes next does not join on to what it has.
    broken: bool,
}

impl Default for Beats {
    fn default() -> Self {
        Self {
            worker: None,
            status: Status::Starting,
            clock: BeatClock::default(),
            epoch: Instant::now(),
            offset: 0.0,
            mono: Vec::new(),
            rate: 0,
            broken: false,
        }
    }
}

impl Beats {
    /// Whether this build can track beats at all.
    pub(crate) const AVAILABLE: bool = true;

    /// Turns tracking on or off. Beats are drawn `offset_ms` after they are captured: as long as
    /// the sound takes to come out of the speakers, less what the display takes.
    pub(crate) fn set(&mut self, on: bool, offset_ms: i32) {
        self.offset = f64::from(offset_ms) / 1000.0;
        if on == self.worker.is_some() {
            return;
        }
        self.reset();
        if on {
            self.status = Status::Starting;
            self.worker = Some(Worker::start());
        } else if let Some(mut worker) = self.worker.take() {
            worker.stop(self.status == Status::Running);
        }
    }

    pub(crate) fn audio(&mut self, samples: &[f32], format: AudioFormat) {
        if !self.joins(format) {
            return;
        }
        let channels = format.channels();
        self.mono.extend(
            samples
                .chunks_exact(channels)
                .map(|frame| frame.iter().sum::<f32>() / channels as f32),
        );
    }

    pub(crate) fn silence(&mut self, frames: u64, format: AudioFormat) {
        if frames > MAX_SILENCE_S * format.rate() {
            self.reset();
        } else if self.joins(format) {
            self.mono.resize(self.mono.len() + frames as usize, 0.0);
        }
    }

    // Readies the batch for audio at this rate; false while nothing listens.
    fn joins(&mut self, format: AudioFormat) -> bool {
        let rate = format.rate() as u32;
        if self.worker.is_some() && self.rate != rate {
            self.reset();
            self.rate = rate;
        }
        self.worker.is_some()
    }

    /// The stream starts over: another device, format or stretch of audio.
    pub(crate) fn reset(&mut self) {
        self.mono.clear();
        self.clock = BeatClock::default();
        self.broken = true;
    }

    /// Hands over the audio since the last call; `end` is when the last of it was captured.
    pub(crate) fn stamp(&mut self, end: Instant) {
        let Some(audio) = self.worker.as_ref().and_then(|w| w.audio.as_ref()) else {
            return;
        };
        if self.mono.is_empty() {
            return;
        }
        if self.broken {
            self.broken = audio.try_send(Message::Reset).is_err();
        }
        let message = Message::Audio {
            mono: std::mem::take(&mut self.mono),
            rate: self.rate,
            end: self.seconds(end),
        };
        if self.broken {
            return;
        }
        if let Err(TrySendError::Full(_)) = audio.try_send(message) {
            self.broken = true;
        }
    }

    fn seconds(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.epoch).as_secs_f64()
    }

    /// The beats around what is heard `now`, while there is a steady beat.
    pub(crate) fn position(&mut self, now: Instant) -> Option<Position> {
        let worker = self.worker.as_ref()?;
        for event in worker.events.try_iter() {
            match event {
                Event::Status(status) => self.status = status,
                Event::Beat(beat) => {
                    let predicted = self.clock.at(beat.time);
                    self.clock.observe(beat);
                    tracing::debug!(
                        "[beats] heard {:.3}, {:?} BPM, predicted {predicted:?}",
                        beat.time,
                        self.clock.bpm(),
                    );
                }
            }
        }
        self.clock.at(self.seconds(now) - self.offset)
    }

    /// What the settings say about it, unless it simply runs.
    pub(crate) fn status(&self) -> Option<String> {
        self.worker.as_ref()?;
        match &self.status {
            Status::Starting => Some("Starting beat tracking…".into()),
            Status::Downloading => Some("Downloading the beat model (9 MB)…".into()),
            Status::Running => None,
            Status::Failed(error) => Some(format!("Beat tracking is off: {error}")),
        }
    }
}

impl Drop for Beats {
    fn drop(&mut self) {
        self.set(false, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::super::mel::SAMPLE_RATE;
    use super::*;

    #[test]
    fn beats_are_stamped_with_when_their_audio_was_captured() {
        // A stand-in model that hears a beat in every 25th frame it is given (0.5 s), however
        // the frames are batched. Audio captured from t = 100 s, in 256-frame blocks at 48 kHz,
        // its stamps jittering by 3 ms.
        let mut stream = Stream::new(48_000);
        let (mut frame, mut beats) = (0u32, Vec::new());
        let mut end = 100.0;
        for block in 0..1_900u32 {
            end += 256.0 / 48_000.0;
            let jitter = if block % 2 == 0 { 0.003 } else { -0.003 };
            stream.push(&[0.1; 256], end + jitter);
            stream
                .pass(
                    &mut |frames: &[MelFrame], rest, hear| {
                        assert!(!rest && frames.len() >= HOP);
                        for _ in frames {
                            hear(if frame % 25 == 10 { 5.0 } else { -5.0 }, -5.0);
                            frame += 1;
                        }
                        Ok(())
                    },
                    |beat| beats.push(beat.time),
                )
                .unwrap();
        }
        assert!(beats.len() >= 19, "{}", beats.len());
        for (i, time) in beats.iter().enumerate() {
            // The peak's frame, and the two frames from a peak to its beat.
            let expected = 100.0 + (10.0 + 2.0 + 25.0 * i as f64) * FRAME_S;
            assert!((time - expected).abs() < 0.004, "beat {i}: {time} s");
        }
    }

    #[test]
    fn the_model_rests_through_silence() {
        let mut stream = Stream::new(48_000);
        let mut passes = Vec::new();
        for i in 1..=200 {
            stream.push(&[0.0; 480], f64::from(i) * 0.01);
            stream
                .pass(
                    &mut |frames: &[MelFrame], rest, hear| {
                        passes.push(rest);
                        if !rest {
                            frames.iter().for_each(|_| hear(-5.0, -5.0));
                        }
                        Ok(())
                    },
                    |_| panic!("no beat in silence"),
                )
                .unwrap();
        }
        assert!(!passes[0] && *passes.last().unwrap(), "{passes:?}");
    }

    /// The whole path on the GPU against the Python tools' picks on the same audio. Needs a
    /// WebGPU adapter and the model:
    /// `KINDA_MID_BEATS_MODEL=tools/beat-export/live_zero_256.onnx cargo test --features beats -- --ignored webgpu`
    #[test]
    #[ignore = "needs a GPU and the model"]
    fn webgpu_finds_the_reference_beats_in_the_fixture() {
        let path = std::env::var_os("KINDA_MID_BEATS_MODEL").expect("KINDA_MID_BEATS_MODEL");
        let mut model = Model::new(&std::fs::read(path).unwrap()).unwrap();
        let audio = fixture::floats("audio_22050.f32");
        let mut stream = Stream::new(SAMPLE_RATE);
        let (mel, tail) = MelStream::mirrored(&audio);
        stream.mel = mel;
        let (mut found, mut heard, mut worst) = (Vec::new(), 0, 0.0f32);
        let reference = [
            fixture::floats("beat_256_hop8.f32"),
            fixture::floats("downbeat_256_hop8.f32"),
        ];
        for block in audio.chunks(HOP * 441).chain([&tail[..]]) {
            // Only the times' spacing matters here.
            let end = (stream.samples + block.len() as u64) as f64 / f64::from(SAMPLE_RATE);
            stream.push(block, end);
            stream
                .pass(
                    &mut |frames: &[MelFrame], _, hear| {
                        model.run(frames, |beat, downbeat| {
                            worst = worst
                                .max((beat - reference[0][heard]).abs())
                                .max((downbeat - reference[1][heard]).abs());
                            heard += 1;
                            hear(beat, downbeat);
                        })
                    },
                    |beat| found.push((beat.time / FRAME_S).round() as i64 - 2),
                )
                .unwrap();
        }
        println!("max abs logit diff {worst:.2e} over {heard} frames");
        assert!(heard == 512 && worst < 0.05, "{heard} frames, {worst}");
        assert_eq!(
            found,
            [
                37, 70, 106, 141, 176, 212, 247, 282, 317, 352, 385, 425, 457, 493
            ]
        );
    }
}
