//! On Android and iOS, FFmpeg is linked into the app from static libraries
//! (scripts/android-ffmpeg.sh and scripts/ios-ffmpeg.sh build them).
//! ffmpeg-sys-next links FFmpeg's own libraries (and, on iOS, Apple's
//! frameworks such as VideoToolbox); this adds x264, which FFmpeg's encoder
//! calls, and the system libraries FFmpeg uses on a phone. Nothing happens
//! elsewhere.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os != "android" && os != "ios" {
        return;
    }
    if let Some(dir) = std::env::var_os("FFMPEG_DIR") {
        // Android: one FFMPEG_DIR for every phone type, lib/arm64 and
        // lib/x64, the folders ffmpeg-sys-next looks in too. iOS: one
        // FFMPEG_DIR per build (phone or simulator), with a plain lib.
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
    let system: &[&str] = if os == "android" { &["z", "m", "log"] } else { &["z"] };
    for lib in system {
        println!("cargo:rustc-link-lib={lib}");
    }
}
