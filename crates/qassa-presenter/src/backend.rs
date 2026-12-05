//! What makes a presenter video: the helper program (MuseTalk, in the
//! Presenter pack's own Python), or a stand-in for tests that draws a mouth
//! opening with the loudness of the new words, the same every time.

use crate::protocol::{decode, encode, is_message, FaceAt, FromHelper, LipSyncJob, PhotoJob, ToHelper};
use crate::{PresenterError, PresenterResult};
use qassa_media::{Mp4Writer, RgbaFrame, VideoDecoder, VideoQuality};
use qassa_timeline::Time;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// `progress(stage, share)` returns false to stop.
pub type Progress<'a> = &'a mut dyn FnMut(&str, f32) -> bool;

pub trait Presenter {
    /// Writes `job.out`: the stretch with the lips moved to the new words.
    fn lip_sync(&mut self, job: &LipSyncJob, progress: Progress) -> PresenterResult<()>;
    /// Writes `job.out`: the photo saying the words.
    fn photo(&mut self, job: &PhotoJob, progress: Progress) -> PresenterResult<()>;
}

/// Pictures per second of the stand-in's videos.
pub const FAKE_FPS: u32 = 30;

/// Loudness of `pcm` (at `rate`) around second `t`, 0..1.
pub fn level_at(pcm: &[f32], rate: u32, t: f64, window: f64) -> f32 {
    let a = ((t * rate as f64) as usize).min(pcm.len());
    let b = (((t + window) * rate as f64) as usize).min(pcm.len());
    if b <= a {
        return 0.0;
    }
    let rms = (pcm[a..b].iter().map(|s| s * s).sum::<f32>() / (b - a) as f32).sqrt();
    (rms * 4.0).min(1.0)
}

/// The face box nearest to `t` (within a second), else the middle.
pub fn face_near(faces: &[FaceAt], t: f64) -> [f32; 4] {
    faces
        .iter()
        .filter_map(|f| f.rect.map(|r| ((f.t - t).abs(), r)))
        .filter(|(d, _)| *d <= 1.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, r)| r)
        .unwrap_or([0.3, 0.2, 0.4, 0.45])
}

/// Draws a dark mouth on the face, open by `level` (0..1).
pub fn draw_mouth(frame: &mut RgbaFrame, face: [f32; 4], level: f32) {
    let (w, h) = (frame.width as f32, frame.height as f32);
    let cx = (face[0] + face[2] / 2.0) * w;
    let cy = (face[1] + face[3] * 0.78) * h;
    let rx = (face[2] * 0.2 * w).max(2.0);
    let ry = (face[3] * (0.02 + 0.09 * level) * h).max(1.0);
    let (x0, x1) = ((cx - rx).max(0.0) as u32, ((cx + rx) as u32).min(frame.width));
    let (y0, y1) = ((cy - ry).max(0.0) as u32, ((cy + ry) as u32).min(frame.height));
    for y in y0..y1 {
        for x in x0..x1 {
            let dx = (x as f32 + 0.5 - cx) / rx;
            let dy = (y as f32 + 0.5 - cy) / ry;
            if dx * dx + dy * dy <= 1.0 {
                let i = ((y * frame.width + x) * 4) as usize;
                frame.data[i..i + 3].copy_from_slice(&[90, 20, 30]);
            }
        }
    }
}

/// An even size (the encoder needs one), no bigger than the picture.
fn even(frame: RgbaFrame) -> RgbaFrame {
    let (w, h) = (frame.width & !1, frame.height & !1);
    if (w, h) == (frame.width, frame.height) {
        return frame;
    }
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let row = (y * frame.width * 4) as usize;
        data.extend_from_slice(&frame.data[row..row + (w * 4) as usize]);
    }
    RgbaFrame { width: w, height: h, data, time: frame.time }
}

fn read_audio(path: &str) -> PresenterResult<(Vec<f32>, u32)> {
    Ok(qassa_clone::audio::read_wav(Path::new(path))?)
}

/// The stand-in: the source pictures with a mouth drawn on, opening with the
/// new words' loudness (a still photo the same way).
#[derive(Default)]
pub struct FakePresenter;

impl FakePresenter {
    fn write(out: &str, frames: usize, progress: Progress, mut picture: impl FnMut(usize) -> PresenterResult<RgbaFrame>) -> PresenterResult<()> {
        let mut writer: Option<Mp4Writer> = None;
        for i in 0..frames.max(1) {
            let frame = even(picture(i)?);
            let w = match writer.as_mut() {
                Some(w) => w,
                None => writer.insert(Mp4Writer::create(
                    out,
                    frame.width,
                    frame.height,
                    (FAKE_FPS as i32, 1),
                    0,
                    VideoQuality { hardware: false, ..VideoQuality::default() },
                )?),
            };
            w.write_video(&frame, i as i64)?;
            if !progress("frames", (i + 1) as f32 / frames.max(1) as f32) {
                drop(writer);
                let _ = std::fs::remove_file(out);
                return Err(PresenterError::Cancelled);
            }
        }
        if let Some(w) = writer {
            w.finish()?;
        }
        Ok(())
    }
}

impl Presenter for FakePresenter {
    fn lip_sync(&mut self, job: &LipSyncJob, progress: Progress) -> PresenterResult<()> {
        let (pcm, rate) = read_audio(&job.audio)?;
        let mut dec = VideoDecoder::open(&job.video)?;
        let frames = ((job.to - job.from).max(0.0) * FAKE_FPS as f64).round() as usize;
        let step = 1.0 / FAKE_FPS as f64;
        FakePresenter::write(&job.out, frames, progress, |i| {
            let t = i as f64 * step;
            let mut f = dec.frame_at(Time::from_seconds(job.from + t), job.width.max(2), job.height.max(2))?;
            draw_mouth(&mut f, face_near(&job.faces, t), level_at(&pcm, rate, t, step));
            Ok(f)
        })
    }

    fn photo(&mut self, job: &PhotoJob, progress: Progress) -> PresenterResult<()> {
        let (pcm, rate) = read_audio(&job.audio)?;
        let still = VideoDecoder::open(&job.image)?.frame_at(Time::ZERO, job.width.max(2), job.height.max(2))?;
        let frames = ((pcm.len() as f64 / rate.max(1) as f64) * FAKE_FPS as f64).round() as usize;
        let step = 1.0 / FAKE_FPS as f64;
        let face = job.face.unwrap_or([0.3, 0.2, 0.4, 0.45]);
        FakePresenter::write(&job.out, frames, progress, |i| {
            let mut f = still.clone();
            draw_mouth(&mut f, face, level_at(&pcm, rate, i as f64 * step, step));
            Ok(f)
        })
    }
}

/// The helper program, started once and kept for the jobs that follow.
pub struct Helper {
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<String>,
    /// What runs the models ("cuda", "rocm", "mps", "cpu", "fake").
    pub device: String,
    pub version: String,
    pub modes: Vec<String>,
    next: u64,
}

/// How long the helper may take to start (it loads PyTorch).
pub const START_TIMEOUT: Duration = Duration::from_secs(180);

fn reader(stdout: ChildStdout) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

fn helper_err(code: &str, message: impl Into<String>) -> PresenterError {
    PresenterError::Helper { code: code.into(), message: message.into() }
}

impl Helper {
    /// Starts `python helper.py args…` (what it prints to stderr goes to
    /// `log`) and waits for it to say it is ready.
    pub fn start(python: &Path, script: &Path, args: &[String], log: &Path, timeout: Duration) -> PresenterResult<Helper> {
        let err = std::fs::File::create(log)?;
        let mut cmd = Command::new(python);
        cmd.arg(script).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(err).env("PYTHONUNBUFFERED", "1").env("PYTHONNOUSERSITE", "1");
        crate::install::no_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| helper_err("noHelper", e.to_string()))?;
        let stdin = child.stdin.take().ok_or_else(|| helper_err("noHelper", "no stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| helper_err("noHelper", "no stdout"))?;
        let lines = reader(stdout);
        let mut h = Helper { child, stdin, lines, device: String::new(), version: String::new(), modes: vec![], next: 1 };
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let line = h.lines.recv_timeout(left).map_err(|_| helper_err("noStart", "the helper did not start"))?;
            if !is_message(&line) {
                continue;
            }
            match decode(&line) {
                Ok(FromHelper::Ready { version, device, modes }) => {
                    h.device = device;
                    h.version = version;
                    h.modes = modes;
                    return Ok(h);
                }
                Ok(FromHelper::Error { code, message, .. }) => return Err(helper_err(&code, message)),
                Ok(_) => continue,
                Err(crate::protocol::ProtocolError::Version(v)) => return Err(helper_err("version", format!("protocol {v}"))),
                Err(_) => continue,
            }
        }
    }

    fn send(&mut self, msg: &ToHelper) -> PresenterResult<()> {
        let mut line = encode(msg);
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).and_then(|_| self.stdin.flush()).map_err(|e| helper_err("stopped", e.to_string()))
    }

    /// A fresh job id.
    pub fn new_id(&mut self) -> String {
        self.next += 1;
        format!("j{}", self.next - 1)
    }

    /// Sends a job and follows it to its end.
    fn follow(&mut self, id: &str, msg: ToHelper, progress: Progress) -> PresenterResult<()> {
        self.send(&msg)?;
        let mut cancelled = false;
        loop {
            let line = match self.lines.recv_timeout(Duration::from_millis(500)) {
                Ok(l) => l,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if let Ok(Some(_)) = self.child.try_wait() {
                        return Err(helper_err("stopped", "the helper stopped"));
                    }
                    if !cancelled && !progress("wait", -1.0) {
                        cancelled = true;
                        self.send(&ToHelper::Cancel { id: id.into() })?;
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(helper_err("stopped", "the helper stopped")),
            };
            if !is_message(&line) {
                continue;
            }
            match decode(&line) {
                Ok(FromHelper::Progress { id: pid, stage, progress: p }) if pid == id => {
                    if !cancelled && !progress(&stage, p) {
                        cancelled = true;
                        self.send(&ToHelper::Cancel { id: id.into() })?;
                    }
                }
                Ok(FromHelper::Done { id: did, .. }) if did == id => {
                    return if cancelled { Err(PresenterError::Cancelled) } else { Ok(()) };
                }
                Ok(FromHelper::Error { id: eid, code, message }) if eid.as_deref().is_none_or(|e| e == id) => {
                    return Err(if code == "cancelled" { PresenterError::Cancelled } else { helper_err(&code, message) });
                }
                _ => {}
            }
        }
    }
}

impl Presenter for Helper {
    fn lip_sync(&mut self, job: &LipSyncJob, progress: Progress) -> PresenterResult<()> {
        self.follow(&job.id, ToHelper::LipSync(job.clone()), progress)
    }

    fn photo(&mut self, job: &PhotoJob, progress: Progress) -> PresenterResult<()> {
        if !self.modes.iter().any(|m| m == "photo") {
            return Err(helper_err("photoNotInPack", "this pack has no photo model"));
        }
        self.follow(&job.id, ToHelper::Photo(job.clone()), progress)
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.send(&ToHelper::Quit);
        for _ in 0..20 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32) -> RgbaFrame {
        RgbaFrame { width: w, height: h, data: vec![200; (w * h * 4) as usize], time: Time::ZERO }
    }

    #[test]
    fn the_mouth_opens_with_the_words() {
        let pcm: Vec<f32> = (0..16_000).map(|i| if i < 8_000 { 0.0 } else { 0.5 * (i as f32 * 0.3).sin() }).collect();
        assert_eq!(level_at(&pcm, 16_000, 0.1, 0.04), 0.0);
        assert!(level_at(&pcm, 16_000, 0.7, 0.04) > 0.9);
        assert_eq!(level_at(&pcm, 16_000, 5.0, 0.04), 0.0, "after the end: quiet");
        let dark = |f: &RgbaFrame| f.data.as_chunks::<4>().0.iter().filter(|p| p[0] == 90).count();
        let (mut shut, mut open) = (solid(100, 100), solid(100, 100));
        draw_mouth(&mut shut, [0.25, 0.25, 0.5, 0.5], 0.0);
        draw_mouth(&mut open, [0.25, 0.25, 0.5, 0.5], 1.0);
        assert!(dark(&open) > dark(&shut) * 3, "{} {}", dark(&open), dark(&shut));
        // Off the edge it stays inside the picture.
        draw_mouth(&mut solid(10, 10), [0.9, 0.9, 0.5, 0.5], 1.0);
    }

    #[test]
    fn the_nearest_face_is_used_within_a_second() {
        let faces =
            vec![FaceAt { t: 0.0, rect: Some([0.1, 0.1, 0.2, 0.2]) }, FaceAt { t: 0.5, rect: None }, FaceAt { t: 1.0, rect: Some([0.5, 0.1, 0.2, 0.2]) }];
        assert_eq!(face_near(&faces, 0.2), [0.1, 0.1, 0.2, 0.2]);
        assert_eq!(face_near(&faces, 0.9), [0.5, 0.1, 0.2, 0.2]);
        assert_eq!(face_near(&faces, 9.0), [0.3, 0.2, 0.4, 0.45], "none near: the middle");
        assert_eq!(even(solid(5, 3)).width, 4);
        assert_eq!(even(solid(5, 3)).data.len(), 4 * 2 * 4);
    }
}
