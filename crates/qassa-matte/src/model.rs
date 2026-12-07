//! The model file and running it on one frame at a time.
// The browser build has no download code, so some imports go unused there.
#![cfg_attr(target_arch = "wasm32", allow(unused_imports))]


use crate::{MatteError, MatteResult};
use qassa_media::RgbaFrame;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tract_onnx::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub struct MatteModel {
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// Robust Video Matting, MobileNetV3, 32-bit: 15 MB, made for people on
/// camera, steady from frame to frame. GPL-3.0, like Qassa.
pub const RVM_MOBILENET: MatteModel = MatteModel {
    file: "rvm_mobilenetv3_fp32.onnx",
    url: "https://github.com/PeterL1n/RobustVideoMatting/releases/download/v1.0.0/rvm_mobilenetv3_fp32.onnx",
    bytes: 14_975_696,
    sha256: "88d4531297118f595bf2fd60f6f566aec2e559393802d1f436c380f0cbbd2828",
};

impl MatteModel {
    pub fn path_in(&self, dir: &Path) -> PathBuf {
        dir.join(self.file)
    }

    pub fn is_ready_in(&self, dir: &Path) -> bool {
        fs::metadata(self.path_in(dir)).is_ok_and(|m| m.len() == self.bytes)
    }
}

/// Downloads `model` from `url` into `dir`, keeping it only if its size and
/// SHA-256 match. `progress(done, total)` returns false to stop.
/// The browser fetches models itself (no ureq there).
#[cfg(target_arch = "wasm32")]
pub fn download_model(_model: &MatteModel, _url: &str, _dir: &Path, _progress: &mut dyn FnMut(u64, u64) -> bool) -> MatteResult<PathBuf> {
    Err(MatteError::Network("not in the browser".into()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn download_model(model: &MatteModel, url: &str, dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> MatteResult<PathBuf> {
    fs::create_dir_all(dir)?;
    let target = model.path_in(dir);
    if model.is_ready_in(dir) {
        return Ok(target);
    }
    let part = dir.join(format!("{}.part", model.file));
    let mut resp = agent().get(url).call().map_err(|e| MatteError::Network(e.to_string()))?;
    let mut body = resp.body_mut().with_config().limit(model.bytes + 1).reader();
    let mut file = File::create(&part)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = body.read(&mut buf).map_err(|e| MatteError::Network(e.to_string()))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
        done += n as u64;
        if !progress(done, model.bytes) {
            drop(file);
            let _ = fs::remove_file(&part);
            return Err(MatteError::Cancelled);
        }
    }
    file.sync_all()?;
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if done != model.bytes || sum != model.sha256 {
        let _ = fs::remove_file(&part);
        return Err(MatteError::Damaged);
    }
    fs::rename(&part, &target)?;
    Ok(target)
}

type Plan = std::sync::Arc<TypedRunnableModel>;

/// Size of the picture the model looks at; the long side. Enough for the
/// outline of a person; the mask is smoothly scaled up to the frame.
pub const MODEL_SIDE: u32 = 256;
/// RVM can shrink inside and refine back up, but tract gets that step's
/// sizes wrong, so the picture goes in at the size it is worked on.
const DOWNSAMPLE: f32 = 1.0;
/// Channels of the four memories RVM keeps between frames, and how much
/// smaller than the inner picture each one is.
const MEMORY: [(usize, usize); 4] = [(16, 2), (20, 4), (40, 8), (64, 16)];

/// Finds the person in frames of one size, in order. Remembers the last
/// frames; call [`Matter::forget`] after a jump.
pub struct Matter {
    plan: Plan,
    width: usize,
    height: usize,
    memory: Vec<Tensor>,
}

impl Matter {
    /// Loads the model for frames `width` x `height` (each a multiple of 16:
    /// see [`Matter::size_for`]).
    pub fn new(model: &Path, width: u32, height: u32) -> MatteResult<Matter> {
        let (w, h) = (width as usize, height as usize);
        let err = |e: TractError| MatteError::Model(format!("{e:#}"));
        let onnx = tract_onnx::onnx();
        let mut proto = onnx.proto_model_for_path(model).map_err(err)?;
        // tract knows "half_pixel", which only differs from PyTorch's
        // variant for outputs one pixel wide.
        if let Some(graph) = proto.graph.as_mut() {
            for node in graph.node.iter_mut() {
                for a in node.attribute.iter_mut() {
                    if a.name == "coordinate_transformation_mode" && a.s == b"pytorch_half_pixel" {
                        a.s = b"half_pixel".to_vec();
                    }
                }
            }
        }
        let mut m = onnx.model_for_proto_model(&proto).map_err(err)?;
        m.set_input_fact(0, f32::fact([1, 3, h, w]).into()).map_err(err)?;
        let (ih, iw) = inner(h, w);
        for (k, (c, d)) in MEMORY.iter().enumerate() {
            m.set_input_fact(k + 1, f32::fact([1, *c, ih.div_ceil(*d), iw.div_ceil(*d)]).into()).map_err(err)?;
        }
        m.set_input_fact(5, InferenceFact::from(tensor1(&[DOWNSAMPLE]))).map_err(err)?;
        let plan = m.into_optimized().map_err(err)?.into_runnable().map_err(err)?;
        let mut matter = Matter { plan, width: w, height: h, memory: Vec::new() };
        matter.forget();
        Ok(matter)
    }

    /// The model size for a picture `w` x `h`: the long side 256 (or less for
    /// a small picture), both sides multiples of 16.
    pub fn size_for(w: u32, h: u32) -> (u32, u32) {
        let scale = (MODEL_SIDE as f32 / w.max(h) as f32).min(1.0);
        let r = |v: u32| (((v as f32 * scale) / 16.0).round() as u32).max(1) * 16;
        (r(w), r(h))
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    /// Starts again with no memory of earlier frames.
    pub fn forget(&mut self) {
        let (ih, iw) = inner(self.height, self.width);
        self.memory = MEMORY.iter().map(|(c, d)| Tensor::zero::<f32>(&[1, *c, ih.div_ceil(*d), iw.div_ceil(*d)]).expect("zero tensor")).collect();
    }

    /// How much each pixel is the person, 0..255, at the size the model
    /// returns (given back with it). `frame` must be the model's size.
    pub fn mask(&mut self, frame: &RgbaFrame) -> MatteResult<(u32, u32, Vec<u8>)> {
        if frame.width as usize != self.width || frame.height as usize != self.height {
            return Err(MatteError::Model(format!("frame is {}x{}, model wants {}x{}", frame.width, frame.height, self.width, self.height)));
        }
        let (w, h) = (self.width, self.height);
        let src = tract_ndarray::Array4::from_shape_fn((1, 3, h, w), |(_, c, y, x)| frame.data[(y * w + x) * 4 + c] as f32 / 255.0);
        let mut inputs: TVec<TValue> = tvec![src.into_tensor().into()];
        for m in &self.memory {
            inputs.push(m.clone().into());
        }
        inputs.push(tensor1(&[DOWNSAMPLE]).into());
        let out = self.plan.run(inputs).map_err(|e| MatteError::Model(format!("{e:#}")))?;
        let pha = out[1].to_plain_array_view::<f32>().map_err(|e| MatteError::Model(e.to_string()))?;
        let shape = pha.shape().to_vec();
        let (mh, mw) = (shape[2], shape[3]);
        let alpha: Vec<u8> = pha.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
        self.memory = out[2..6].iter().map(|t| t.clone().into_tensor()).collect();
        Ok((mw as u32, mh as u32, alpha))
    }
}

fn inner(h: usize, w: usize) -> (usize, usize) {
    ((h as f32 * DOWNSAMPLE) as usize, (w as f32 * DOWNSAMPLE) as usize)
}

/// An HTTP client that also trusts the computer's own certificates, so
/// downloads work behind company networks and antivirus that check HTTPS.
#[cfg(not(target_arch = "wasm32"))]
fn agent() -> ureq::Agent {
    qassa_net::agent()
}
