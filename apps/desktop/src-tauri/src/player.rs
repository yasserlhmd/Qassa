//! Audio playback: a thread that mixes the timeline ahead of time into a
//! ring buffer, which the sound card's callback drains.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use qassa_engine::{to_samples, AudioMixer};
use qassa_timeline::{Time, Timeline};
use qassa_timeline::TICKS_PER_SECOND;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

/// Where playback really is: counted from the samples the sound card has
/// taken, so the picture can follow the sound instead of the wall clock.
#[derive(Default)]
pub struct AudioClock {
    /// Bumped on every play, so callbacks of an old stream are ignored.
    epoch: AtomicU64,
    running: AtomicBool,
    start_sample: AtomicI64,
    /// Timeline frames handed to the sound card (underrun silence excluded).
    frames: AtomicU64,
    rate: AtomicU32,
    /// How long a sample takes from the callback to the speaker.
    latency_ns: AtomicU64,
}

impl AudioClock {
    /// The timeline time being heard now, or `None` when no sound is playing.
    pub fn position(&self) -> Option<Time> {
        if !self.running.load(Ordering::Acquire) {
            return None;
        }
        Some(heard_position(
            self.start_sample.load(Ordering::Relaxed),
            self.frames.load(Ordering::Relaxed),
            self.rate.load(Ordering::Relaxed),
            Duration::from_nanos(self.latency_ns.load(Ordering::Relaxed)),
        ))
    }
}

/// Timeline time of the sample at the speaker: start plus frames played,
/// minus what is still in the device buffer.
pub fn heard_position(start_sample: i64, frames: u64, rate: u32, latency: Duration) -> Time {
    if rate == 0 {
        return Time::ZERO;
    }
    let sample = start_sample as i128 + frames as i128;
    let ticks = sample * TICKS_PER_SECOND as i128 / rate as i128 - latency.as_nanos() as i128 * TICKS_PER_SECOND as i128 / 1_000_000_000;
    let start = start_sample as i128 * TICKS_PER_SECOND as i128 / rate as i128;
    Time(ticks.max(start) as i64)
}

enum Msg {
    Play { timeline: Timeline, from: Time, epoch: u64 },
    Update(Timeline),
    Stop,
}

/// Handle to the playback thread. Cheap to call from Tauri commands.
pub struct AudioPlayer {
    tx: Sender<Msg>,
    clock: Arc<AudioClock>,
}

impl AudioPlayer {
    pub fn new() -> AudioPlayer {
        let (tx, rx) = channel::<Msg>();
        let clock = Arc::new(AudioClock::default());
        let thread_clock = clock.clone();
        std::thread::Builder::new()
            .name("qassa-audio".into())
            .spawn(move || {
                let mut active: Option<Active> = None;
                loop {
                    let msg = if active.is_some() {
                        match rx.recv_timeout(Duration::from_millis(5)) {
                            Ok(m) => Some(m),
                            Err(RecvTimeoutError::Timeout) => None,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    } else {
                        match rx.recv() {
                            Ok(m) => Some(m),
                            Err(_) => return,
                        }
                    };
                    match msg {
                        Some(Msg::Play { timeline, from, epoch }) => {
                            drop(active.take()); // close the old stream first
                            active = Active::start(timeline, from, thread_clock.clone(), epoch)
                                .map_err(|e| eprintln!("audio playback unavailable: {e}"))
                                .ok();
                        }
                        Some(Msg::Update(tl)) => {
                            if let Some(a) = &mut active {
                                a.mixer.set_timeline(tl);
                            }
                        }
                        Some(Msg::Stop) => {
                            active = None;
                            thread_clock.running.store(false, Ordering::Release);
                        }
                        None => {}
                    }
                    if let Some(a) = &mut active {
                        a.fill();
                    }
                }
            })
            .expect("audio thread starts");
        AudioPlayer { tx, clock }
    }

    pub fn play(&self, timeline: Timeline, from: Time) {
        // Reset now, so a position asked for right after this is never the old one.
        let epoch = self.clock.epoch.fetch_add(1, Ordering::AcqRel) + 1;
        self.clock.running.store(false, Ordering::Release);
        let _ = self.tx.send(Msg::Play { timeline, from, epoch });
    }

    pub fn position(&self) -> Option<Time> {
        self.clock.position()
    }

    pub fn update(&self, timeline: Timeline) {
        let _ = self.tx.send(Msg::Update(timeline));
    }

    pub fn stop(&self) {
        self.clock.epoch.fetch_add(1, Ordering::AcqRel);
        self.clock.running.store(false, Ordering::Release);
        let _ = self.tx.send(Msg::Stop);
    }
}

/// Frames mixed per step.
const CHUNK: usize = 1024;

struct Active {
    _stream: cpal::Stream,
    producer: rtrb::Producer<f32>,
    mixer: AudioMixer,
    /// Next timeline sample to mix.
    pos: i64,
    channels: usize,
    stereo: Vec<f32>,
}

impl Active {
    fn start(timeline: Timeline, from: Time, clock: Arc<AudioClock>, epoch: u64) -> Result<Active, String> {
        let device = cpal::default_host().default_output_device().ok_or("no output device")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let rate = config.sample_rate;
        let channels = config.channels as usize;
        // About a quarter second queued: enough to ride out a slow decode.
        let (producer, consumer) = rtrb::RingBuffer::<f32>::new(rate as usize / 4 * channels);
        if clock.epoch.load(Ordering::Acquire) != epoch {
            return Err("superseded".into());
        }
        let start_sample = to_samples(from, rate);
        clock.start_sample.store(start_sample, Ordering::Relaxed);
        clock.frames.store(0, Ordering::Relaxed);
        clock.rate.store(rate, Ordering::Relaxed);
        clock.latency_ns.store(0, Ordering::Relaxed);
        let tap = Tap { clock: clock.clone(), epoch, channels, rate };
        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, consumer, tap),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, consumer, tap),
            cpal::SampleFormat::I32 => build::<i32>(&device, &config, consumer, tap),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, consumer, tap),
            cpal::SampleFormat::F64 => build::<f64>(&device, &config, consumer, tap),
            other => return Err(format!("unsupported sample format {other}")),
        }?;
        let mut active = Active {
            _stream: stream,
            producer,
            mixer: AudioMixer::new(timeline, rate),
            pos: start_sample,
            channels,
            stereo: vec![0.0; CHUNK * 2],
        };
        active.fill(); // queue audio before the sound card asks for it
        active._stream.play().map_err(|e| e.to_string())?;
        if clock.epoch.load(Ordering::Acquire) == epoch {
            clock.running.store(true, Ordering::Release);
        }
        Ok(active)
    }

    fn fill(&mut self) {
        while self.producer.slots() >= CHUNK * self.channels {
            self.mixer.mix(self.pos, &mut self.stereo);
            self.pos += CHUNK as i64;
            for pair in self.stereo.chunks_exact(2) {
                for ch in 0..self.channels {
                    let s = match (self.channels, ch) {
                        (1, _) => (pair[0] + pair[1]) * 0.5,
                        (_, 0) => pair[0],
                        (_, 1) => pair[1],
                        _ => 0.0,
                    };
                    let _ = self.producer.push(s);
                }
            }
        }
    }
}

/// What the sound card callback reports back to the clock.
struct Tap {
    clock: Arc<AudioClock>,
    epoch: u64,
    channels: usize,
    rate: u32,
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut consumer: rtrb::Consumer<f32>,
    tap: Tap,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream(
            config.clone(),
            move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                let mut taken = 0u64;
                for out in data.iter_mut() {
                    // Silence on underrun rather than a glitchy repeat.
                    *out = T::from_sample(match consumer.pop() {
                        Ok(s) => {
                            taken += 1;
                            s
                        }
                        Err(_) => 0.0,
                    });
                }
                if tap.clock.epoch.load(Ordering::Relaxed) == tap.epoch {
                    let ts = info.timestamp();
                    // This buffer starts playing after `playback - callback`,
                    // and all of it is still ahead of the speaker.
                    let frames = (data.len() / tap.channels) as u64;
                    let ahead = ts.playback.duration_since(ts.callback)
                        + Duration::from_nanos(frames * 1_000_000_000 / tap.rate.max(1) as u64);
                    tap.clock.latency_ns.store(ahead.as_nanos() as u64, Ordering::Relaxed);
                    tap.clock.frames.fetch_add(taken / tap.channels as u64, Ordering::Relaxed);
                }
            },
            |err| eprintln!("audio stream error: {err}"),
            None,
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heard_position_counts_frames_and_subtracts_latency() {
        let s = |x: f64| Time::from_seconds(x);
        // Started at 2 s (96000 at 48 kHz), 1 s of frames taken, nothing buffered.
        assert_eq!(heard_position(96_000, 48_000, 48_000, Duration::ZERO), s(3.0));
        // 50 ms still in the device buffer.
        assert_eq!(heard_position(96_000, 48_000, 48_000, Duration::from_millis(50)), s(2.95));
        // Never earlier than where playback started.
        assert_eq!(heard_position(96_000, 100, 48_000, Duration::from_millis(50)), s(2.0));
        assert_eq!(heard_position(0, 10, 0, Duration::ZERO), Time::ZERO);
    }
}
