//! Finds the speaker's face in a video, to keep it in frame when the video
//! is made vertical. Uses SeetaFace's frontal detector through rustface:
//! pure Rust, with its 1.2 MB model built into the program (BSD licence,
//! see assets/models/SeetaFace-LICENSE.txt). Nothing is downloaded.

use crate::EngineResult;
use qassa_media::{RgbaFrame, VideoDecoder};
use qassa_timeline::{steady_framing, Framing, Time};
use std::path::Path;

const MODEL: &[u8] = include_bytes!("../assets/models/seeta_fd_frontal_v1.0.bin");

/// Frames are looked at this small: plenty for a face that matters.
const LOOK_SIZE: u32 = 480;
/// Looks twice a second.
pub const FACE_STEP: Time = Time(qassa_timeline::TICKS_PER_SECOND / 2);

pub struct FaceFinder {
    detector: Box<dyn rustface::Detector>,
}

impl Default for FaceFinder {
    fn default() -> FaceFinder {
        FaceFinder::new()
    }
}

impl FaceFinder {
    pub fn new() -> FaceFinder {
        let model = rustface::read_model(MODEL).expect("the built-in face model is valid");
        let mut detector = rustface::create_detector_with_model(model);
        detector.set_min_face_size(24);
        detector.set_score_thresh(2.0);
        detector.set_pyramid_scale_factor(0.8);
        detector.set_slide_window_step(4, 4);
        FaceFinder { detector }
    }

    /// Centre of the biggest face, as fractions of the picture's width and height.
    pub fn biggest_face(&mut self, frame: &RgbaFrame) -> Option<(f32, f32)> {
        let (w, h) = (frame.width, frame.height);
        let gray: Vec<u8> = frame.data.as_chunks::<4>().0.iter().map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8).collect();
        let image = rustface::ImageData::new(&gray, w, h);
        let faces = self.detector.detect(&image);
        let best = faces.iter().max_by_key(|f| f.bbox().width() * f.bbox().height())?;
        let b = best.bbox();
        let cx = (b.x() as f32 + b.width() as f32 / 2.0) / w as f32;
        let cy = (b.y() as f32 + b.height() as f32 / 2.0) / h as f32;
        Some((cx.clamp(0.0, 1.0), cy.clamp(0.0, 1.0)))
    }

    /// How tall the biggest face is, as a part of the picture's height.
    pub fn biggest_face_height(&mut self, frame: &RgbaFrame) -> Option<f32> {
        let gray: Vec<u8> = frame.data.as_chunks::<4>().0.iter().map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8).collect();
        let image = rustface::ImageData::new(&gray, frame.width, frame.height);
        let faces = self.detector.detect(&image);
        let best = faces.iter().max_by_key(|f| f.bbox().width() * f.bbox().height())?;
        Some((best.bbox().height() as f32 / frame.height.max(1) as f32).clamp(0.0, 1.0))
    }

    /// Every face in the picture, biggest first, as (left, top, width,
    /// height) shares of the picture. Used by the clip check and the
    /// ready-to-post check (captions over a face, a face cut off).
    pub fn face_boxes(&mut self, frame: &RgbaFrame) -> Vec<[f32; 4]> {
        let (w, h) = (frame.width.max(1) as f32, frame.height.max(1) as f32);
        let gray: Vec<u8> = frame.data.as_chunks::<4>().0.iter().map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8).collect();
        let image = rustface::ImageData::new(&gray, frame.width, frame.height);
        let mut faces: Vec<[f32; 4]> = self
            .detector
            .detect(&image)
            .iter()
            .map(|f| {
                let b = f.bbox();
                [b.x() as f32 / w, b.y() as f32 / h, b.width() as f32 / w, b.height() as f32 / h]
            })
            .collect();
        faces.sort_by(|a, b| (b[2] * b[3]).total_cmp(&(a[2] * a[3])));
        faces
    }

    /// Looks for the face in `[from, to)` of a video every [`FACE_STEP`].
    /// `progress` gets 0..1 and returns false to stop.
    pub fn track(
        &mut self,
        path: impl AsRef<Path>,
        from: Time,
        to: Time,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> EngineResult<Vec<(Time, Option<(f32, f32)>)>> {
        let mut decoder = VideoDecoder::open(path)?;
        let mut out = Vec::new();
        let mut t = from;
        let span = (to - from).0.max(1) as f32;
        while t < to {
            let frame = decoder.frame_at(t, LOOK_SIZE, LOOK_SIZE)?;
            out.push((t, self.biggest_face(&frame)));
            if !progress((t - from).0 as f32 / span) {
                break;
            }
            t = t + FACE_STEP;
        }
        Ok(out)
    }

    /// Calm framing that follows the face through `[from, to)` of a video.
    pub fn framing(&mut self, path: impl AsRef<Path>, from: Time, to: Time, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<Framing> {
        Ok(steady_framing(&self.track(path, from, to, progress)?))
    }
}
