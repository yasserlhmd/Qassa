//! How Qassa and the presenter helper talk: one JSON object per line over
//! the helper's stdin and stdout, each with the protocol version `v`.
//! Messages of a kind this side doesn't know are read as [`FromHelper::Other`]
//! and skipped, so a newer helper can add messages without breaking an
//! older Qassa; a different `v` is refused.

use serde::{Deserialize, Serialize};

/// Bumped when a message changes meaning.
pub const PROTOCOL: u32 = 1;

/// Where the face is at a moment of the stretch: `t` seconds from its start,
/// `rect` as (left, top, width, height) shares of the picture, or none.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceAt {
    pub t: f64,
    pub rect: Option<[f32; 4]>,
}

/// Move the lips in `video` from `from` to `to` (seconds of the file) to
/// match `audio` (a WAV as long as the stretch), into `out` (an MP4 with no
/// sound, as long as the stretch).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LipSyncJob {
    pub id: String,
    pub video: String,
    pub from: f64,
    pub to: f64,
    pub audio: String,
    pub out: String,
    pub width: u32,
    pub height: u32,
    pub faces: Vec<FaceAt>,
}

/// Make the person in a still `image` say `audio`, into `out`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoJob {
    pub id: String,
    pub image: String,
    pub audio: String,
    pub out: String,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub face: Option<[f32; 4]>,
}

/// Qassa to the helper.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ToHelper {
    LipSync(LipSyncJob),
    Photo(PhotoJob),
    Cancel { id: String },
    Quit,
}

/// The helper to Qassa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum FromHelper {
    /// Started and loaded: its version, what runs the models ("cuda",
    /// "rocm", "mps", "cpu" or "fake") and the jobs it can do.
    Ready {
        version: String,
        device: String,
        #[serde(default)]
        modes: Vec<String>,
    },
    Progress {
        id: String,
        stage: String,
        progress: f32,
    },
    Done {
        id: String,
        out: String,
    },
    /// `code` is one of "cancelled", "noModel", "noTorch", "noGpu",
    /// "outOfMemory", "badJob", "photoNotInPack", "version", "failed".
    Error {
        #[serde(default)]
        id: Option<String>,
        code: String,
        #[serde(default)]
        message: String,
    },
    Log {
        #[serde(default)]
        message: String,
    },
    /// A message this Qassa doesn't know.
    #[serde(other)]
    Other,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolError {
    #[error("the helper sent something that is not a message")]
    NotJson,
    #[error("the helper speaks protocol {0}, Qassa speaks {PROTOCOL}")]
    Version(u32),
}

/// One line to send (no newline at the end).
pub fn encode(msg: &ToHelper) -> String {
    let mut v = serde_json::to_value(msg).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.insert("v".into(), PROTOCOL.into());
    }
    v.to_string()
}

/// A line the helper sent.
pub fn decode(line: &str) -> Result<FromHelper, ProtocolError> {
    let v: serde_json::Value = serde_json::from_str(line.trim()).map_err(|_| ProtocolError::NotJson)?;
    let version = v.get("v").and_then(|x| x.as_u64()).ok_or(ProtocolError::NotJson)? as u32;
    if version != PROTOCOL {
        return Err(ProtocolError::Version(version));
    }
    serde_json::from_value(v).map_err(|_| ProtocolError::NotJson)
}

/// Lines a helper writes that are not messages (a library printing to
/// stdout) are skipped rather than taken as a broken helper.
pub fn is_message(line: &str) -> bool {
    line.trim_start().starts_with('{')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> LipSyncJob {
        LipSyncJob {
            id: "j1".into(),
            video: "/v/talk.mp4".into(),
            from: 1.5,
            to: 4.0,
            audio: "/v/new.wav".into(),
            out: "/v/out.mp4".into(),
            width: 640,
            height: 360,
            faces: vec![FaceAt { t: 0.0, rect: Some([0.4, 0.2, 0.2, 0.35]) }, FaceAt { t: 0.5, rect: None }],
        }
    }

    #[test]
    fn jobs_go_out_as_one_line_with_the_version() {
        let line = encode(&ToHelper::LipSync(job()));
        assert!(!line.contains('\n'));
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["v"], 1);
        assert_eq!(v["type"], "lipSync");
        assert_eq!(v["faces"][1]["rect"], serde_json::Value::Null);
        assert_eq!(v["from"], 1.5);
        let back: ToHelper = serde_json::from_value(v).unwrap();
        assert_eq!(back, ToHelper::LipSync(job()));
        let parse = |s: String| serde_json::from_str::<serde_json::Value>(&s).unwrap();
        assert_eq!(parse(encode(&ToHelper::Cancel { id: "j1".into() })), serde_json::json!({"v": 1, "type": "cancel", "id": "j1"}));
        assert_eq!(parse(encode(&ToHelper::Quit)), serde_json::json!({"v": 1, "type": "quit"}));
        let photo = encode(&ToHelper::Photo(PhotoJob {
            id: "p".into(),
            image: "a.png".into(),
            audio: "b.wav".into(),
            out: "c.mp4".into(),
            fps: 25,
            width: 512,
            height: 512,
            face: None,
        }));
        assert!(photo.contains(r#""type":"photo""#), "{photo}");
    }

    #[test]
    fn helper_messages_are_read_and_unknown_ones_skipped() {
        assert_eq!(
            decode(r#"{"v":1,"type":"ready","version":"1.10.0","device":"cuda","modes":["lipSync"]}"#),
            Ok(FromHelper::Ready { version: "1.10.0".into(), device: "cuda".into(), modes: vec!["lipSync".into()] })
        );
        assert_eq!(
            decode(r#"{"v":1,"type":"progress","id":"j1","stage":"frames","progress":0.25}"#),
            Ok(FromHelper::Progress { id: "j1".into(), stage: "frames".into(), progress: 0.25 })
        );
        assert_eq!(decode(r#"{"v":1,"type":"done","id":"j1","out":"/o.mp4"}"#), Ok(FromHelper::Done { id: "j1".into(), out: "/o.mp4".into() }));
        assert_eq!(
            decode(r#"{"v":1,"type":"error","id":null,"code":"noTorch"}"#),
            Ok(FromHelper::Error { id: None, code: "noTorch".into(), message: String::new() })
        );
        assert_eq!(decode(r#"{"v":1,"type":"somethingNew","x":3}"#), Ok(FromHelper::Other));
        assert_eq!(decode(r#"{"v":2,"type":"ready"}"#), Err(ProtocolError::Version(2)));
        assert_eq!(decode("Loading weights..."), Err(ProtocolError::NotJson));
        assert_eq!(decode(r#"{"type":"ready"}"#), Err(ProtocolError::NotJson), "no version");
        assert!(is_message(r#"  {"v":1}"#) && !is_message("100%|████|"));
    }
}
