//! whisper.cpp through whisper-rs.

use crate::{from_centis, SpeechError, SpeechResult, Transcriber};
use qassa_timeline::Word;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

pub struct WhisperTranscriber {
    ctx: WhisperContext,
    path: String,
    /// Loaded for the graphics card (builds with `vulkan`, `metal` or `cuda`).
    gpu: bool,
    /// Spellings to keep (see [`Transcriber::set_hint`]).
    hint: String,
}

/// `QASSA_NO_GPU=1` keeps all AI on the processor, for a troublesome driver.
pub fn gpu_allowed() -> bool {
    cfg!(any(feature = "vulkan", feature = "metal", feature = "cuda")) && std::env::var_os("QASSA_NO_GPU").is_none_or(|v| v != "1")
}

fn context(path: &str, gpu: bool) -> SpeechResult<WhisperContext> {
    let mut params = WhisperContextParameters::default();
    params.use_gpu(gpu);
    WhisperContext::new_with_params(path, params).map_err(|e| SpeechError::Model(e.to_string()))
}

impl WhisperTranscriber {
    /// Loads the model, on the graphics card when this build and computer
    /// allow it, else (or if that fails) on the processor.
    pub fn load(model: impl AsRef<Path>) -> SpeechResult<WhisperTranscriber> {
        let path = model.as_ref().to_str().ok_or_else(|| SpeechError::Model("model path is not text".into()))?.to_owned();
        if gpu_allowed() {
            if let Ok(ctx) = context(&path, true) {
                return Ok(WhisperTranscriber { ctx, path, gpu: true, hint: String::new() });
            }
        }
        Ok(WhisperTranscriber { ctx: context(&path, false)?, path, gpu: false, hint: String::new() })
    }

    pub fn on_gpu(&self) -> bool {
        self.gpu
    }
}

impl Transcriber for WhisperTranscriber {
    fn transcribe(&mut self, pcm: &[f32], language: Option<&str>, progress: &mut dyn FnMut(f32) -> bool) -> SpeechResult<(String, Vec<Word>)> {
        match self.run(pcm, language, progress) {
            // A graphics card that runs out of memory or trips its driver:
            // do it again on the processor, which always works.
            Err(SpeechError::Model(_)) if self.gpu => {
                self.ctx = context(&self.path, false)?;
                self.gpu = false;
                self.run(pcm, language, progress)
            }
            other => other,
        }
    }

    fn set_hint(&mut self, hint: &str) {
        self.hint = hint.to_owned();
    }

    fn fits_voice(&self) -> bool {
        true
    }
}

impl WhisperTranscriber {
    fn run(&mut self, pcm: &[f32], language: Option<&str>, progress: &mut dyn FnMut(f32) -> bool) -> SpeechResult<(String, Vec<Word>)> {
        let mut state = self.ctx.create_state().map_err(|e| SpeechError::Model(e.to_string()))?;
        let mut params = FullParams::new(SamplingStrategy::BeamSearch { beam_size: 5, patience: -1.0 });
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        params.set_n_threads(threads as i32);
        params.set_language(Some(language.unwrap_or("auto")));
        params.set_translate(false);
        // Whisper leaves hesitations out unless its prompt has some; keep them
        // so "Remove filler words" can find them.
        // The person's word notes go after it, so names are spelled their way.
        let prompt = crate::initial_prompt(language, &self.hint);
        if let Some(prompt) = &prompt {
            params.set_initial_prompt(prompt);
        }
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        // One segment per word, each with its own times.
        params.set_token_timestamps(true);
        params.set_max_len(1);
        params.set_split_on_word(true);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);

        // whisper.cpp reports progress and asks about cancelling from its own
        // threads; pass that through to the caller's callback here.
        let latest = Arc::new(Mutex::new(0.0f32));
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let latest = latest.clone();
            params.set_progress_callback_safe(move |p: i32| *latest.lock().unwrap_or_else(|e| e.into_inner()) = p as f32 / 100.0);
        }
        // Not set_abort_callback_safe: whisper-rs 0.16 hands whisper.cpp a
        // pointer of the wrong type there, so the check reads junk, says
        // "stop" and every run ends in "failed to encode". A plain function
        // reading our flag instead.
        // SAFETY: `cancel` outlives `state.full` below, which is the only
        // time whisper.cpp calls `should_stop`.
        unsafe {
            params.set_abort_callback(Some(should_stop));
            params.set_abort_callback_user_data(Arc::as_ptr(&cancel).cast_mut().cast());
        }
        let result = std::thread::scope(|s| {
            let worker = s.spawn(|| state.full(params, pcm).map(|_| state));
            while !worker.is_finished() {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if !progress(*latest.lock().unwrap_or_else(|e| e.into_inner())) {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
            worker.join().expect("whisper thread")
        });
        if cancel.load(Ordering::Relaxed) {
            return Err(SpeechError::Cancelled);
        }
        let state = result.map_err(|e| SpeechError::Model(e.to_string()))?;
        let lang = whisper_rs::get_lang_str(state.full_lang_id_from_state()).unwrap_or("en").to_string();
        let mut words = Vec::new();
        for i in 0..state.full_n_segments() {
            let Some(seg) = state.get_segment(i) else { continue };
            let text = seg.to_str_lossy().map(|t| t.into_owned()).unwrap_or_default();
            words.push(Word::new(text, from_centis(seg.start_timestamp()), from_centis(seg.end_timestamp())));
        }
        progress(1.0);
        Ok((lang, words))
    }
}

/// Asked by whisper.cpp between steps; true stops the run.
unsafe extern "C" fn should_stop(flag: *mut std::ffi::c_void) -> bool {
    // SAFETY: `flag` is the `AtomicBool` set in `run`, alive while whisper.cpp runs.
    unsafe { &*flag.cast::<AtomicBool>() }.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_stop_reads_the_flag() {
        let flag = AtomicBool::new(false);
        let ptr = std::ptr::from_ref(&flag).cast_mut().cast();
        assert!(!unsafe { should_stop(ptr) });
        flag.store(true, Ordering::Relaxed);
        assert!(unsafe { should_stop(ptr) });
    }

    /// With a real model (QASSA_WHISPER_MODEL=path, QASSA_WHISPER_CLIP=a
    /// talking clip): words come back instead of "failed to encode".
    #[test]
    fn a_real_model_writes_words() {
        let (Some(model), Some(clip)) = (std::env::var_os("QASSA_WHISPER_MODEL"), std::env::var_os("QASSA_WHISPER_CLIP")) else {
            return;
        };
        let pcm = crate::load_pcm(clip).unwrap();
        let mut t = WhisperTranscriber::load(model).unwrap();
        let (_, words) = t.transcribe(&pcm, None, &mut |_| true).unwrap();
        assert!(!words.is_empty());
    }
}
