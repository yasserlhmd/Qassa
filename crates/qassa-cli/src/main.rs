//! `qassa`: Qassa without a window.
//!
//! - `qassa export PROJECT.qassa -o OUT.mp4` renders a saved project.
//! - `qassa make FILES... -o OUT.mp4 --style fast-hype` puts files on a new
//!   timeline, applies a style and renders it.
//! - `qassa batch FOLDER -o OUTDIR --style calm-vlog` does `make` for every
//!   video in a folder, one video each.
//! - `qassa styles` lists the ready-made styles; `qassa info FILE` describes a
//!   media file.
//!
//! Nothing leaves the computer. Progress goes to stderr, results to stdout.

mod run;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match run::parse(args).and_then(run::run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("qassa: {e}");
            ExitCode::from(if e.starts_with("usage") { 2 } else { 1 })
        }
    }
}
