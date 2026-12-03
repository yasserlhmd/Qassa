//! Audio playback: a thread that mixes the timeline ahead of time into a
//! ring buffer, which the sound card's callback drains.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use sard_engine::{to_samples, AudioMixer};
use sard_timeline::{Time, Timeline};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;

enum Msg {
    Play { timeline: Timeline, from: Time },
    Update(Timeline),
    Stop,
}

/// Handle to the playback thread. Cheap to call from Tauri commands.
pub struct AudioPlayer {
    tx: Sender<Msg>,
}

impl AudioPlayer {
    pub fn new() -> AudioPlayer {
        let (tx, rx) = channel::<Msg>();
        std::thread::Builder::new()
            .name("sard-audio".into())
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
                        Some(Msg::Play { timeline, from }) => {
                            drop(active.take()); // close the old stream first
                            active = Active::start(timeline, from)
                                .map_err(|e| eprintln!("audio playback unavailable: {e}"))
                                .ok();
                        }
                        Some(Msg::Update(tl)) => {
                            if let Some(a) = &mut active {
                                a.mixer.set_timeline(tl);
                            }
                        }
                        Some(Msg::Stop) => active = None,
                        None => {}
                    }
                    if let Some(a) = &mut active {
                        a.fill();
                    }
                }
            })
            .expect("audio thread starts");
        AudioPlayer { tx }
    }

    pub fn play(&self, timeline: Timeline, from: Time) {
        let _ = self.tx.send(Msg::Play { timeline, from });
    }

    pub fn update(&self, timeline: Timeline) {
        let _ = self.tx.send(Msg::Update(timeline));
    }

    pub fn stop(&self) {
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
    fn start(timeline: Timeline, from: Time) -> Result<Active, String> {
        let device = cpal::default_host().default_output_device().ok_or("no output device")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let rate = config.sample_rate;
        let channels = config.channels as usize;
        // About a quarter second queued: enough to ride out a slow decode.
        let (producer, consumer) = rtrb::RingBuffer::<f32>::new(rate as usize / 4 * channels);
        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, consumer),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, consumer),
            cpal::SampleFormat::I32 => build::<i32>(&device, &config, consumer),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, consumer),
            cpal::SampleFormat::F64 => build::<f64>(&device, &config, consumer),
            other => return Err(format!("unsupported sample format {other}")),
        }?;
        let mut active = Active {
            _stream: stream,
            producer,
            mixer: AudioMixer::new(timeline, rate),
            pos: to_samples(from, rate),
            channels,
            stereo: vec![0.0; CHUNK * 2],
        };
        active.fill(); // queue audio before the sound card asks for it
        active._stream.play().map_err(|e| e.to_string())?;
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

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut consumer: rtrb::Consumer<f32>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream(
            config.clone(),
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                for out in data.iter_mut() {
                    // Silence on underrun rather than a glitchy repeat.
                    *out = T::from_sample(consumer.pop().unwrap_or(0.0));
                }
            },
            |err| eprintln!("audio stream error: {err}"),
            None,
        )
        .map_err(|e| e.to_string())
}
