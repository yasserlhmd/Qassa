//! The JavaScript side of [`Session`](crate::Session): what the web app's
//! platform layer calls. Errors come back as thrown strings.

use crate::{Exporter, Session, WebMedia};
use qassa_timeline::{Id, Look, Time, Timeline};
use wasm_bindgen::prelude::*;

fn js<T, E: ToString>(r: Result<T, E>) -> Result<T, JsValue> {
    r.map_err(|e| JsValue::from_str(&e.to_string()))
}

fn script_lang(lang: &str) -> qassa_ads::Lang {
    serde_json::from_value(serde_json::Value::String(lang.to_owned())).unwrap_or_default()
}

#[wasm_bindgen]
pub struct WebSession(Session);

impl Default for WebSession {
    fn default() -> WebSession {
        WebSession::new()
    }
}

#[wasm_bindgen]
impl WebSession {
    #[wasm_bindgen(constructor)]
    pub fn new() -> WebSession {
        WebSession(Session::new())
    }

    pub fn snapshot(&self) -> String {
        self.0.snapshot_json()
    }

    pub fn load(&mut self, json: &str, path: Option<String>) -> Result<String, JsValue> {
        js(self.0.load(json, path))?;
        Ok(self.0.snapshot_json())
    }

    /// A new project from timeline JSON (settings, brand, captions style).
    pub fn start(&mut self, json: &str, path: Option<String>) -> Result<String, JsValue> {
        let timeline = js(Timeline::from_json(json))?;
        self.0.start(timeline, path);
        Ok(self.0.snapshot_json())
    }

    pub fn empty(&mut self) -> String {
        self.0 = Session::new();
        self.0.snapshot_json()
    }

    #[wasm_bindgen(js_name = timelineJson)]
    pub fn timeline_json(&self) -> String {
        self.0.timeline_json()
    }

    #[wasm_bindgen(js_name = savedAs)]
    pub fn saved_as(&mut self, path: String) -> String {
        self.0.saved_as(path);
        self.0.snapshot_json()
    }

    pub fn register(&self, path: &str, media_json: &str) -> Result<(), JsValue> {
        let media: WebMedia = js(serde_json::from_str(media_json))?;
        self.0.register(path, &media);
        Ok(())
    }

    pub fn import(&mut self, paths_json: &str) -> Result<String, JsValue> {
        let paths: Vec<String> = js(serde_json::from_str(paths_json))?;
        js(self.0.import(&paths))?;
        Ok(self.0.snapshot_json())
    }

    pub fn execute(&mut self, command_json: &str) -> Result<String, JsValue> {
        js(self.0.execute_json(command_json))?;
        Ok(self.0.snapshot_json())
    }

    #[wasm_bindgen(js_name = chatPlan)]
    pub fn chat_plan(&self, request: &str) -> Result<String, JsValue> {
        js(serde_json::to_string(&self.0.chat_plan(request)))
    }

    #[wasm_bindgen(js_name = chatDiagnose)]
    pub fn chat_diagnose(symptom: &str) -> Result<String, JsValue> {
        js(serde_json::to_string(&Session::chat_diagnose(symptom)))
    }

    #[wasm_bindgen(js_name = ideaQuestions)]
    pub fn idea_questions(brief: &str, lang: &str) -> Result<String, JsValue> {
        let brief: qassa_ads::IdeaBrief = js(serde_json::from_str(brief))?;
        js(serde_json::to_string(&qassa_ads::idea_questions(&brief, script_lang(lang))))
    }

    #[wasm_bindgen(js_name = ideaAnswer)]
    pub fn idea_answer(brief: &str, id: &str, value: &str) -> Result<String, JsValue> {
        let mut brief: qassa_ads::IdeaBrief = js(serde_json::from_str(brief))?;
        qassa_ads::idea_answer(&mut brief, id, value);
        js(serde_json::to_string(&brief))
    }

    #[wasm_bindgen(js_name = ideaPlan)]
    pub fn idea_plan(brief: &str, lang: &str) -> Result<String, JsValue> {
        let brief: qassa_ads::IdeaBrief = js(serde_json::from_str(brief))?;
        js(serde_json::to_string(&qassa_ads::idea_plan(&brief, script_lang(lang))))
    }

    #[wasm_bindgen(js_name = ideaCheck)]
    pub fn idea_check(brief: &str, script: &str) -> Result<String, JsValue> {
        let brief: qassa_ads::IdeaBrief = js(serde_json::from_str(brief))?;
        let script: qassa_ads::Script = js(serde_json::from_str(script))?;
        js(serde_json::to_string(&qassa_ads::idea_check(&brief, &script)))
    }

    /// Common points for an everyday subject, as JSON (none for others).
    #[wasm_bindgen(js_name = commonPoints)]
    pub fn common_points(topic: &str, arabic: bool) -> Result<String, JsValue> {
        js(serde_json::to_string(&qassa_director::tips::common_points(topic, arabic)))
    }

    #[wasm_bindgen(js_name = ideaTextVideo)]
    pub fn idea_text_video(&mut self, video: &str, backdrops: &str) -> Result<String, JsValue> {
        let video: qassa_draft::TextVideo = js(serde_json::from_str(video))?;
        let backdrops: Vec<String> = js(serde_json::from_str(backdrops))?;
        js(self.0.idea_text_video(&video, &backdrops))?;
        Ok(self.0.snapshot_json())
    }

    #[wasm_bindgen(js_name = cardPicture)]
    pub fn card_picture(width: u32, height: u32, look: usize, card: usize) -> Vec<u8> {
        crate::card_picture(width, height, look, card)
    }

    /// `mood` as the screens name it ("calm"): a WAV file for the length.
    #[wasm_bindgen(js_name = musicWav)]
    pub fn music_wav(mood: &str, seconds: f32, seed: f64) -> Result<Vec<u8>, JsValue> {
        let mood = js(serde_json::from_value(serde_json::Value::String(mood.to_owned())))?;
        Ok(crate::music_wav(mood, seconds, seed as u64))
    }

    #[wasm_bindgen(js_name = addMusic)]
    pub fn add_music(&mut self, path: &str) -> Result<String, JsValue> {
        js(self.0.add_music(path))?;
        Ok(self.0.snapshot_json())
    }

    #[wasm_bindgen(js_name = makeVertical)]
    pub fn make_vertical(&mut self) -> Result<String, JsValue> {
        js(self.0.make_vertical())?;
        Ok(self.0.snapshot_json())
    }

    #[wasm_bindgen(js_name = executeAll)]
    pub fn execute_all(&mut self, label: &str, commands_json: &str, revision: Option<f64>) -> Result<String, JsValue> {
        let commands: Vec<qassa_timeline::Command> = js(serde_json::from_str(commands_json))?;
        js(self.0.execute_all(label, &commands, revision.map(|r| r as u64)))?;
        Ok(self.0.snapshot_json())
    }

    #[wasm_bindgen(js_name = postCheck)]
    pub fn post_check(&self, where_to: &str) -> Result<String, JsValue> {
        js(self.0.post_check(where_to))
    }

    #[wasm_bindgen(js_name = clipCheck)]
    pub fn clip_check(&self, assets_json: &str) -> Result<String, JsValue> {
        let assets: Vec<Id> = js(serde_json::from_str(assets_json))?;
        Ok(self.0.clip_check(&assets))
    }

    /// The part of a tall frame no app button covers, or null.
    #[wasm_bindgen(js_name = safeArea)]
    pub fn safe_area(where_to: &str, width: u32, height: u32) -> String {
        use qassa_checks::post::{placement_for, safe_area};
        let area = if where_to == "youtube" { None } else { safe_area(placement_for(where_to), width, height) };
        serde_json::to_string(&area).unwrap_or_else(|_| "null".into())
    }

    pub fn undo(&mut self) -> String {
        self.0.undo();
        self.0.snapshot_json()
    }

    pub fn redo(&mut self) -> String {
        self.0.redo();
        self.0.snapshot_json()
    }

    #[wasm_bindgen(js_name = newId)]
    pub fn new_id(&mut self, prefix: &str) -> String {
        self.0.new_id(prefix)
    }

    /// Ticks are i64 on the Rust side; JavaScript numbers hold them exactly
    /// for days of video.
    pub fn render(&mut self, time: f64, max_w: u32, max_h: u32) -> Result<Vec<u8>, JsValue> {
        js(self.0.render(Time(time as i64), max_w, max_h))
    }

    #[wasm_bindgen(js_name = lookPreviews)]
    pub fn look_previews(&mut self, time: f64, size: u32, clips_json: &str, looks_json: &str) -> Result<Vec<u8>, JsValue> {
        let clips: Vec<Id> = js(serde_json::from_str(clips_json))?;
        let looks: Vec<Option<Look>> = js(serde_json::from_str(looks_json))?;
        js(self.0.look_previews(Time(time as i64), size, &clips, &looks))
    }

    #[wasm_bindgen(js_name = autoLook)]
    pub fn auto_look(&mut self, clip: &str) -> Result<String, JsValue> {
        let look = js(self.0.auto_look(&Id(clip.to_owned())))?;
        js(serde_json::to_string(&look))
    }

    pub fn mix(&mut self, start: f64, frames: usize, rate: u32) -> Vec<f32> {
        self.0.mix(start as i64, frames, rate)
    }

    pub fn exporter(&self, width: u32, height: u32) -> Result<WebExporter, JsValue> {
        let size = (width > 0 && height > 0).then_some((width, height));
        Ok(WebExporter(js(Exporter::new(self.0.timeline(), size))?))
    }
}

#[wasm_bindgen]
pub struct WebExporter(Exporter);

#[wasm_bindgen]
impl WebExporter {
    #[wasm_bindgen(getter)]
    pub fn frames(&self) -> f64 {
        self.0.frames as f64
    }
    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.0.width
    }
    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.0.height
    }
    #[wasm_bindgen(getter)]
    pub fn fps(&self) -> f64 {
        self.0.fps.num as f64 / self.0.fps.den as f64
    }
    #[wasm_bindgen(getter, js_name = sampleRate)]
    pub fn sample_rate(&self) -> u32 {
        self.0.sample_rate
    }
    /// Timeline ticks of frame `i`.
    #[wasm_bindgen(js_name = frameTime)]
    pub fn frame_time(&self, i: f64) -> f64 {
        self.0.frame_time(i as i64).0 as f64
    }
    pub fn frame(&mut self, i: f64) -> Result<Vec<u8>, JsValue> {
        js(self.0.frame(i as i64))
    }
    #[wasm_bindgen(js_name = prepareSound)]
    pub fn prepare_sound(&mut self) -> Result<(), JsValue> {
        js(self.0.prepare_sound())
    }
    pub fn sound(&mut self, i: f64) -> Vec<f32> {
        self.0.sound(i as i64)
    }
}

/// Gives the picture of `path` at `time` (ticks).
#[wasm_bindgen(js_name = pushFrame)]
pub fn push_frame(path: &str, time: f64, width: u32, height: u32, data: Vec<u8>) {
    qassa_media::push_frame(path, Time(time as i64), width, height, data);
}

/// Gives the whole sound of `path`: interleaved stereo at `rate`.
#[wasm_bindgen(js_name = pushAudio)]
pub fn push_audio(path: &str, rate: u32, samples: Vec<f32>) {
    qassa_media::push_audio(path, rate, samples);
}

#[wasm_bindgen(js_name = hasAudio)]
pub fn has_audio(path: &str) -> bool {
    qassa_media::has_audio_data(path)
}

/// Opens a copy of a file for a check; its path, or null when not open.
#[wasm_bindgen(js_name = openCopy)]
pub fn open_copy(path: &str) -> Option<String> {
    qassa_media::open_copy(path).then(|| qassa_media::copy_path(path))
}

/// Closes a copy made by `openCopy` and forgets its pictures.
#[wasm_bindgen(js_name = closeCopy)]
pub fn close_copy(path: &str) {
    qassa_media::unregister(&qassa_media::copy_path(path));
}

/// Pictures asked for but not given since the last call: JSON
/// `[[path, ticks], ...]`.
#[wasm_bindgen(js_name = takeWanted)]
pub fn take_wanted() -> String {
    let wanted: Vec<(String, i64)> = qassa_media::take_wanted().into_iter().map(|(p, t)| (p, t.0)).collect();
    serde_json::to_string(&wanted).unwrap_or_else(|_| "[]".into())
}

#[wasm_bindgen]
pub fn thumbnails(path: &str, duration: f64, height: u32) -> Result<Vec<u8>, JsValue> {
    js(crate::thumbnails(path, duration as i64, height))
}

#[wasm_bindgen]
pub fn waveform(path: &str) -> Result<Vec<u8>, JsValue> {
    js(qassa_media::waveform(path, 50))
}

/// Shows Rust panics in the browser's console instead of "unreachable".
#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        web_log(&format!("Qassa engine: {info}"));
    }));
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn web_log(s: &str);
}
