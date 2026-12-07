//! How far each part of a photo is, for depth motion: Depth Anything V2
//! Small (Apache-2.0) through tract, the pure-Rust ONNX runtime Qassa
//! already uses for background removal. Nothing native, no graphics card.

use crate::parallax::DepthMap;
use crate::{MakeError, MakeResult};
use qassa_media::RgbaFrame;
use std::path::Path;
use tract_onnx::prelude::*;

/// The side of the square picture the model looks at (a multiple of 14,
/// its patch size): 518, as it was trained.
pub const SIDE: usize = 518;
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];

/// Something that tells how near each part of a picture is.
pub trait DepthModel {
    fn depth(&mut self, picture: &RgbaFrame) -> MakeResult<DepthMap>;
}

type Plan = std::sync::Arc<TypedRunnableModel>;

pub struct DepthAnything {
    plan: Plan,
    side: usize,
}

fn err(e: impl std::fmt::Display) -> MakeError {
    MakeError::Failed(format!("depth model: {e}"))
}

impl DepthAnything {
    /// Loads the model file.
    pub fn load(path: &Path) -> MakeResult<DepthAnything> {
        let proto = tract_onnx::onnx().proto_model_for_path(path).map_err(err)?;
        DepthAnything::from_proto(&proto, SIDE)
    }

    /// From a read model, looking at pictures `side` x `side`.
    pub fn from_proto(proto: &tract_onnx::pb::ModelProto, side: usize) -> MakeResult<DepthAnything> {
        let mut m = tract_onnx::onnx().model_for_proto_model(proto).map_err(err)?;
        m.set_input_fact(0, f32::fact([1, 3, side, side]).into()).map_err(err)?;
        let plan = m.into_optimized().map_err(err)?.into_runnable().map_err(err)?;
        Ok(DepthAnything { plan, side })
    }
}

/// The picture as the model wants it: square, 0..1, normalised by
/// ImageNet's mean and spread, channels first.
pub fn input(picture: &RgbaFrame, side: usize) -> tract_ndarray::Array4<f32> {
    let (w, h) = (picture.width as usize, picture.height as usize);
    tract_ndarray::Array4::from_shape_fn((1, 3, side, side), |(_, c, y, x)| {
        let sx = ((x as f32 + 0.5) * w as f32 / side as f32) as usize;
        let sy = ((y as f32 + 0.5) * h as f32 / side as f32) as usize;
        let v = picture.data.get((sy.min(h.saturating_sub(1)) * w + sx.min(w.saturating_sub(1))) * 4 + c).copied().unwrap_or(0) as f32 / 255.0;
        (v - MEAN[c]) / STD[c]
    })
}

impl DepthModel for DepthAnything {
    fn depth(&mut self, picture: &RgbaFrame) -> MakeResult<DepthMap> {
        if picture.width == 0 || picture.height == 0 {
            return Err(MakeError::Failed("empty picture".into()));
        }
        let x = input(picture, self.side);
        let out = self.plan.run(tvec![x.into_tensor().into()]).map_err(err)?;
        let view = out[0].to_plain_array_view::<f32>().map_err(err)?;
        let shape = view.shape().to_vec();
        if shape.len() < 2 {
            return Err(err(format!("unexpected output {shape:?}")));
        }
        let (h, w) = (shape[shape.len() - 2], shape[shape.len() - 1]);
        let raw: Vec<f32> = view.iter().copied().take(w * h).collect();
        // Bigger means nearer in what Depth Anything gives.
        Ok(DepthMap::from_relative(w as u32, h as u32, &raw))
    }
}

/// A stand-in for tests and the app's test mode: the bottom of a picture
/// is near and the top far (as in most photos), brighter a little nearer.
#[derive(Default)]
pub struct FakeDepth;

impl DepthModel for FakeDepth {
    fn depth(&mut self, picture: &RgbaFrame) -> MakeResult<DepthMap> {
        let (w, h) = (64usize, 64usize);
        let (pw, ph) = (picture.width.max(1) as usize, picture.height.max(1) as usize);
        let raw: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let p = ((y * ph / h).min(ph - 1) * pw + (x * pw / w).min(pw - 1)) * 4;
                let light = picture.data.get(p..p + 3).map_or(0.0, |c| (c[0] as f32 + c[1] as f32 + c[2] as f32) / 765.0);
                y as f32 / h as f32 * 0.8 + light * 0.2
            })
            .collect();
        Ok(DepthMap::from_relative(w as u32, h as u32, &raw))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tract_onnx::pb;

    /// A tiny stand-in for the real model, run through tract the same way:
    /// "depth" is the brightness (the mean of the three channels), in the
    /// real model's input and output shapes.
    pub fn tiny_model() -> pb::ModelProto {
        let dims = |d: &[i64]| pb::TensorShapeProto {
            dim: d
                .iter()
                .map(|v| pb::tensor_shape_proto::Dimension { value: Some(pb::tensor_shape_proto::dimension::Value::DimValue(*v)), ..Default::default() })
                .collect(),
        };
        let value = |name: &str, d: &[i64]| pb::ValueInfoProto {
            name: name.into(),
            r#type: Some(pb::TypeProto {
                value: Some(pb::type_proto::Value::TensorType(pb::type_proto::Tensor { elem_type: 1, shape: Some(dims(d)) })),
                ..Default::default()
            }),
            ..Default::default()
        };
        let axes = pb::AttributeProto { name: "axes".into(), r#type: 7, ints: vec![1], ..Default::default() };
        let keep = pb::AttributeProto { name: "keepdims".into(), r#type: 2, i: 0, ..Default::default() };
        let node = pb::NodeProto {
            input: vec!["pixel_values".into()],
            output: vec!["predicted_depth".into()],
            op_type: "ReduceMean".into(),
            attribute: vec![axes, keep],
            ..Default::default()
        };
        let graph = pb::GraphProto {
            node: vec![node],
            name: "tiny-depth".into(),
            input: vec![value("pixel_values", &[1, 3, 28, 28])],
            output: vec![value("predicted_depth", &[1, 28, 28])],
            ..Default::default()
        };
        pb::ModelProto {
            ir_version: 8,
            opset_import: vec![pb::OperatorSetIdProto { domain: String::new(), version: 13 }],
            graph: Some(graph),
            ..Default::default()
        }
    }

    fn half_bright(w: u32, h: u32) -> RgbaFrame {
        let data = (0..w * h).flat_map(|i| if i / w >= h / 2 { [230, 230, 230, 255] } else { [20, 20, 20, 255] }).collect();
        RgbaFrame { width: w, height: h, data, time: qassa_timeline::Time::ZERO }
    }

    #[test]
    fn the_model_runs_through_tract_from_a_file() {
        use prost::Message;
        let dir = std::env::temp_dir().join(format!("qassa-depth-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tiny.onnx");
        std::fs::write(&file, tiny_model().encode_to_vec()).unwrap();
        let proto = tract_onnx::onnx().proto_model_for_path(&file).unwrap();
        let mut model = DepthAnything::from_proto(&proto, 28).unwrap();
        let d = model.depth(&half_bright(40, 30)).unwrap();
        assert_eq!((d.width, d.height), (28, 28));
        assert!(d.at(0.5, 0.9) > 0.9 && d.at(0.5, 0.1) < 0.1, "the bright half is nearer: {} {}", d.at(0.5, 0.9), d.at(0.5, 0.1));
        // A file that is not a model is refused in words.
        std::fs::write(&file, b"not a model").unwrap();
        assert!(DepthAnything::load(&file).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_input_is_normalised_like_imagenet() {
        let x = input(&half_bright(10, 10), 14);
        assert_eq!(x.shape(), &[1, 3, 14, 14]);
        let top = x[[0, 0, 0, 0]];
        assert!((top - (20.0 / 255.0 - 0.485) / 0.229).abs() < 1e-4);
        assert!(x[[0, 2, 13, 0]] > 1.0);
    }

    #[test]
    fn the_stand_in_puts_the_bottom_near() {
        let d = FakeDepth.depth(&half_bright(30, 30)).unwrap();
        assert!(d.at(0.5, 0.95) > d.at(0.5, 0.05));
    }
}
