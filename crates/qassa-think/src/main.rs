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
}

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
    let gpu = llama_cpp_2::list_llama_ggml_backend_devices().into_iter().find(|d| {
        matches!(d.device_type, llama_cpp_2::LlamaBackendDeviceType::Gpu | llama_cpp_2::LlamaBackendDeviceType::IntegratedGpu)
    });
    say(serde_json::json!({ "device": gpu.map(|d| if d.description.is_empty() { d.name } else { d.description }) }));
    let vocab = model.vocab();
    let tokens = vocab.tokenize(req.prompt.as_bytes(), false, true);
    let need = tokens.len() as u32 + req.max_tokens + 8;
    let n_ctx = need.min(req.context.max(1024));
    if tokens.len() as u32 + 16 > n_ctx {
        return Err(format!("the text is too long for the model ({} tokens)", tokens.len()));
    }
    let threads = std::thread::available_parallelism().map(|n| n.get() as i32).unwrap_or(4).clamp(1, 16);
    const BATCH: usize = 512;
    let cparams = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(n_ctx))
        .with_n_batch(BATCH as u32)
        .with_n_threads(threads)
        .with_n_threads_batch(threads);
    let mut ctx = model.new_context(&backend, cparams).map_err(|e| format!("could not start the model: {e}"))?;

    // Reading the prompt is most of the work: 80 % of the progress bar.
    let mut batch = LlamaBatch::new(BATCH, 1);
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

    let mut chain = Vec::new();
    if let Some(g) = &req.grammar {
        chain.push(LlamaSampler::grammar(&model, g, "root").map_err(|e| format!("bad grammar: {e}"))?);
    }
    // Qwen's advice for answers without thinking, a little cooler for steady JSON.
    chain.push(LlamaSampler::penalties(model.n_vocab(), 64, 1.0, 0.0, 0.3));
    chain.push(LlamaSampler::top_k(20));
    chain.push(LlamaSampler::top_p(0.8, 1));
    chain.push(LlamaSampler::temp(0.5));
    chain.push(LlamaSampler::dist(req.seed));
    let mut sampler = LlamaSampler::chain_simple(chain);

    let mut out = Vec::new();
    let mut pos = total as i32;
    let mut last = 0.0;
    for n in 0..req.max_tokens {
        // Samples and records the token (the grammar moves on with it).
        let token = sampler.sample(&ctx, batch.n_tokens() - 1);
        if vocab.is_eog(token) {
            break;
        }
        out.extend(vocab.token_to_piece(token, false, None));
        batch.clear();
        batch.add(token, pos, &[0], true).map_err(|e| e.to_string())?;
        pos += 1;
        ctx.decode(&mut batch).map_err(|e| format!("the model failed: {e}"))?;
        let p = 0.8 + 0.2 * n as f32 / req.max_tokens as f32;
        if p - last >= 0.01 {
            last = p;
            progress(p);
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}
