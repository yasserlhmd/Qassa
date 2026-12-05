//! On Android, FFmpeg is linked into the app from static libraries
//! (scripts/android-ffmpeg.sh builds them). ffmpeg-sys-next links FFmpeg's
//! own libraries; this adds x264, which FFmpeg's encoder calls, and the
//! system libraries FFmpeg uses on a phone. Nothing happens elsewhere.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        return;
    }
    if let Some(dir) = std::env::var_os("FFMPEG_DIR") {
        // One FFMPEG_DIR for every phone type: lib/arm64 and lib/x64, the
        // folders ffmpeg-sys-next looks in too.
        let lib = PathBuf::from(dir).join("lib");
        let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
            Ok("aarch64") => "arm64",
            Ok("x86_64") => "x64",
            _ => "",
        };
        let lib = if !arch.is_empty() && lib.join(arch).is_dir() { lib.join(arch) } else { lib };
        println!("cargo:rustc-link-search=native={}", lib.display());
        if lib.join("libx264.a").exists() {
            println!("cargo:rustc-link-lib=static=x264");
        }
    }
    for system in ["z", "m", "log"] {
        println!("cargo:rustc-link-lib={system}");
    }
}
