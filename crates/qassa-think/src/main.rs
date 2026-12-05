//! `qassa-think`: reads one request as JSON on stdin, runs the language model
//! on it and writes JSON lines on stdout: `{"progress":0.4}` while it reads
//! the prompt and writes, then `{"text":"..."}` or `{"error":"..."}`.
//! Before that it says where the model runs: `{"device":"NVIDIA ..."}`, or
//! `{"device":null}` on the processor.
//! The app kills the process to cancel.

use serde::Deserialize;
use std::io::{Read, Write};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    model: String,
    prompt: String,
    #[serde(default)]
    grammar: Option<String>,
    #[serde(default = "default_max")]
    max_tokens: u32,
    #[serde(default = "default_ctx")]
    context: u32,
    #[serde(default)]
    seed: u32,
    /// Pictures for a model that sees (Qwen3-VL): their files, and the
    /// model's vision projector. The prompt marks each with `<__media__>`.
    #[serde(default)]
    images: Vec<String>,
    #[serde(default)]
    projector: Option<String>,
    /// Sampling for this request (a voice model wants its own); the default
    /// is tuned for steady JSON answers.
    #[serde(default)]
    sampling: Option<Sampling>,
    /// Write special tokens out as text (a voice model's `<|speech_N|>`).
    #[serde(default)]
    special: bool,
    /// Stop once the answer contains this text (it is left out).
    #[serde(default)]
    stop: Option<String>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
struct Sampling {
    temperature: f32,
    top_k: i32,
    top_p: f32,
    repeat_penalty: f32,
}

const STEADY: Sampling = Sampling { temperature: 0.5, top_k: 20, top_p: 0.8, repeat_penalty: 1.0 };

fn default_max() -> u32 {
    1024
}
fn default_ctx() -> u32 {
    16384
}

fn say(value: serde_json::Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{value}");
    let _ = out.flush();
}

fn main() {
    let mut input = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut input) {
        say(serde_json::json!({ "error": format!("could not read the request: {e}") }));
        std::process::exit(2);
    }
    let req: Request = match serde_json::from_str(&input) {
        Ok(r) => r,
        Err(e) => {
            say(serde_json::json!({ "error": format!("bad request: {e}") }));
            std::process::exit(2);
        }
    };
    match run(&req, &mut |p| say(serde_json::json!({ "progress": p }))) {
        Ok(text) => say(serde_json::json!({ "text": text })),
        Err(e) => {
            say(serde_json::json!({ "error": e }));
            std::process::exit(1);
        }
    }
}

/// Where `stop` starts in `out`, looking only where the last piece (of
/// `piece_len` bytes) could have finished it.
fn stop_at(out: &[u8], stop: &str, piece_len: usize) -> Option<usize> {
    let stop = stop.as_bytes();
    if stop.is_empty() || out.len() < stop.len() {
        return None;
    }
    let from = out.len().saturating_sub(piece_len + stop.len());
    out[from..].windows(stop.len()).position(|w| w == stop).map(|p| from + p)
}

#[cfg(not(feature = "llama"))]
fn run(_: &Request, _: &mut dyn FnMut(f32)) -> Result<String, String> {
    Err("this build has no language model".into())
}

#[cfg(feature = "llama")]
fn run(req: &Request, progress: &mut dyn FnMut(f32)) -> Result<String, String> {
    use llama_cpp_2::context::params::LlamaContextParams;
    use llama_cpp_2::llama_backend::LlamaBackend;
    use llama_cpp_2::llama_batch::LlamaBatch;
    use llama_cpp_2::model::params::LlamaModelParams;
    use llama_cpp_2::model::LlamaModel;
    use llama_cpp_2::sampling::LlamaSampler;
    use std::num::NonZeroU32;

    let mut backend = LlamaBackend::init().map_err(|e| e.to_string())?;
    backend.void_logs();
    // Everything on the graphics card when there is one; plain CPU otherwise.
    let params = LlamaModelParams::default().with_n_gpu_layers(999);
    let model = LlamaModel::load_from_file(&backend, &req.model, &params).map_err(|e| format!("could not load the model: {e}"))?;
    let gpu = llama_cpp_2::list_llama_ggml_backend_devices()
        .into_iter()
        .find(|d| matches!(d.device_type, llama_cpp_2::LlamaBackendDeviceType::Gpu | llama_cpp_2::LlamaBackendDeviceType::IntegratedGpu));
    say(serde_json::json!({ "device": gpu.map(|d| if d.description.is_empty() { d.name } else { d.description }) }));
    let vocab = model.vocab();
    let threads = std::thread::available_parallelism().map(|n| n.get() as i32).unwrap_or(4).clamp(1, 16);
    const BATCH: usize = 512;
    let mut batch = LlamaBatch::new(BATCH, 1);
    // Where the next token goes, and which output to sample from.
    let (mut ctx, total, mut last_logits) = if req.images.is_empty() {
        let tokens = vocab.tokenize(req.prompt.as_bytes(), false, true);
        let need = tokens.len() as u32 + req.max_tokens + 8;
        let n_ctx = need.min(req.context.max(1024));
        if tokens.len() as u32 + 16 > n_ctx {
            return Err(format!("the text is too long for the model ({} tokens)", tokens.len()));
        }
        let cparams =
            LlamaContextParams::default().with_n_ctx(NonZeroU32::new(n_ctx)).with_n_batch(BATCH as u32).with_n_threads(threads).with_n_threads_batch(threads);
        let mut ctx = model.new_context(&backend, cparams).map_err(|e| format!("could not start the model: {e}"))?;
        // Reading the prompt is most of the work: 80 % of the progress bar.
        let total = tokens.len();
        for (ci, chunk) in tokens.chunks(BATCH).enumerate() {
            batch.clear();
            for (i, t) in chunk.iter().enumerate() {
                let pos = ci * BATCH + i;
                batch.add(*t, pos as i32, &[0], pos + 1 == total).map_err(|e| e.to_string())?;
            }
            ctx.decode(&mut batch).map_err(|e| format!("the model failed: {e}"))?;
            progress(0.8 * ((ci + 1) * BATCH).min(total) as f32 / total as f32);
        }
        (ctx, total, batch.n_tokens() - 1)
    } else {
        see(&backend, &model, req, threads, BATCH, progress)?
    };

    let mut chain = Vec::new();
    if let Some(g) = &req.grammar {
        chain.push(LlamaSampler::grammar(&model, g, "root").map_err(|e| format!("bad grammar: {e}"))?);
    }
    // Qwen's advice for answers without thinking, a little cooler for steady
    // JSON; a request can bring its own (the voice model does).
    let s = req.sampling.unwrap_or(STEADY);
    let presence = if req.sampling.is_some() { 0.0 } else { 0.3 };
    chain.push(LlamaSampler::penalties(model.n_vocab(), 64, s.repeat_penalty, 0.0, presence));
    chain.push(LlamaSampler::top_k(s.top_k));
    chain.push(LlamaSampler::top_p(s.top_p, 1));
    chain.push(LlamaSampler::temp(s.temperature));
    chain.push(LlamaSampler::dist(req.seed));
    let mut sampler = LlamaSampler::chain_simple(chain);

    let mut out = Vec::new();
    let mut pos = total as i32;
    let mut last = 0.0;
    for n in 0..req.max_tokens {
        // Samples and records the token (the grammar moves on with it).
        let token = sampler.sample(&ctx, last_logits);
        if vocab.is_eog(token) {
            break;
        }
        let piece = vocab.token_to_piece(token, req.special, None);
        let piece_len = piece.len();
        out.extend(piece);
        if let Some(at) = req.stop.as_deref().and_then(|s| stop_at(&out, s, piece_len)) {
            out.truncate(at);
            break;
        }
        batch.clear();
        batch.add(token, pos, &[0], true).map_err(|e| e.to_string())?;
        pos += 1;
        ctx.decode(&mut batch).map_err(|e| format!("the model failed: {e}"))?;
        last_logits = batch.n_tokens() - 1;
        let p = 0.8 + 0.2 * n as f32 / req.max_tokens as f32;
        if p - last >= 0.01 {
            last = p;
            progress(p);
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Reads the pictures and the prompt into a new context with the model's
/// vision projector. Returns the context, the next position and the output
/// to sample from.
#[cfg(feature = "llama")]
fn see<'a>(
    backend: &llama_cpp_2::llama_backend::LlamaBackend,
    model: &'a llama_cpp_2::model::LlamaModel,
    req: &Request,
    threads: i32,
    batch: usize,
    progress: &mut dyn FnMut(f32),
) -> Result<(llama_cpp_2::context::LlamaContext<'a>, usize, i32), String> {
    use llama_cpp_2::context::params::LlamaContextParams;
    use llama_cpp_2::mtmd::{MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText};
    use std::num::NonZeroU32;

    let projector = req.projector.as_deref().ok_or("this model can't see pictures (no vision projector)")?;
    // Up to about 768 picture tokens each: enough to read a label, quick on a laptop.
    let params = MtmdContextParams { use_gpu: true, print_timings: false, n_threads: threads, image_max_tokens: 768, ..MtmdContextParams::default() };
    let mut vision = MtmdContext::init_from_file(projector, model, &params).map_err(|e| format!("could not load the vision part: {e}"))?;
    if !vision.support_vision() {
        return Err("this model can't see pictures".into());
    }
    let bitmaps = req
        .images
        .iter()
        .map(|p| MtmdBitmap::from_file(&vision, p, false).map_err(|e| format!("could not read the picture {p}: {e}")))
        .collect::<Result<Vec<_>, _>>()?;
    let refs: Vec<&MtmdBitmap> = bitmaps.iter().collect();
    let chunks = vision
        .tokenize(MtmdInputText { text: req.prompt.clone(), add_special: false, parse_special: true }, &refs)
        .map_err(|e| format!("could not read the pictures: {e}"))?;
    let n_ctx = (chunks.total_tokens() as u32 + req.max_tokens + 64).min(req.context.max(4096));
    // Like the text path: pictures and prompt must leave room to answer.
    if chunks.total_tokens() as u32 + 16 > n_ctx {
        return Err(format!("the pictures are too much for the model at once ({} tokens); try fewer photos", chunks.total_tokens()));
    }
    let cparams =
        LlamaContextParams::default().with_n_ctx(NonZeroU32::new(n_ctx)).with_n_batch(batch as u32).with_n_threads(threads).with_n_threads_batch(threads);
    let mut ctx = model.new_context(backend, cparams).map_err(|e| format!("could not start the model: {e}"))?;
    progress(0.1);
    let next = chunks.eval_chunks(&mut vision, &mut ctx, 0, 0, batch as i32, true).map_err(|e| format!("the model failed on the pictures: {e}"))?;
    progress(0.8);
    Ok((ctx, next as usize, -1))
}

#[cfg(test)]
mod tests {
    use super::stop_at;

    #[test]
    fn the_answer_stops_where_the_stop_text_begins() {
        let out = b"<|speech_1|><|speech_2|><|TARGET_CODES_END|>";
        assert_eq!(stop_at(out, "<|TARGET_CODES_END|>", 20), Some(24));
        assert_eq!(stop_at(b"<|speech_1|>", "<|TARGET_CODES_END|>", 12), None);
        assert_eq!(stop_at(b"abc", "", 1), None);
        // Split over two pieces: found when the second arrives.
        assert_eq!(stop_at(b"xxENDyy", "END", 3), Some(2));
    }
}
