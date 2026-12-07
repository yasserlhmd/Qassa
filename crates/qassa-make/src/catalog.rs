//! What each part of the pack downloads: the model files and the program
//! that runs them, every one at a fixed revision with its SHA-256 (from the
//! model repository's own listing, `lfs.oid` in Hugging Face's tree API,
//! and from the release page's digests for the program builds), with the
//! licence of each and who made it.
//!
//! Chosen for licences that allow any use, commercial too (Apache-2.0 or
//! MIT, weights included). Not used, on purpose: FLUX.1 dev and Depth
//! Anything V2 Base/Large (non-commercial), MusicGen (non-commercial
//! weights), and LTX-Video, HunyuanVideo and SD 3.5 (licences capped by
//! revenue).

use crate::Kind;
use qassa_clone::hf;
use qassa_clone::models::{Digest, ModelFile};

/// The stable-diffusion.cpp release every build below comes from.
pub const SD_RELEASE: &str = "master-920-2f88688";
/// Its licence.
pub const SD_LICENCE: &str = "MIT";

/// How a program build runs the models.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Engine {
    /// Any graphics card with a Vulkan driver (NVIDIA, AMD, Intel).
    Vulkan,
    /// Apple silicon's graphics.
    Metal,
    /// The processor alone (slow).
    Cpu,
}

/// One build of a program, as the project's release publishes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Build {
    pub os: &'static str,
    pub arch: &'static str,
    pub engine: Engine,
    pub file: ModelFile,
}

macro_rules! sd_build {
    ($os:literal, $arch:literal, $engine:expr, $file:literal, $bytes:literal, $sha:literal) => {
        Build {
            os: $os,
            arch: $arch,
            engine: $engine,
            file: ModelFile {
                file: $file,
                url: concat!("https://github.com/leejet/stable-diffusion.cpp/releases/download/master-920-2f88688/", $file),
                approx_bytes: $bytes,
                digest: Digest::Sha256($sha),
            },
        }
    };
}

/// stable-diffusion.cpp's own builds (MIT): the release page's SHA-256 for
/// each file. Sizes are rounded; the digest is what is checked.
pub const SD_BUILDS: [Build; 5] = [
    sd_build!(
        "linux",
        "x86_64",
        Engine::Vulkan,
        "sd-master-2f88688-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip",
        36_900_000,
        "81187de7eef5828816858de076c6d7efe4ee29e1536d22f86338960d5119c574"
    ),
    sd_build!(
        "linux",
        "x86_64",
        Engine::Cpu,
        "sd-master-2f88688-bin-Linux-Ubuntu-24.04-x86_64.zip",
        24_300_000,
        "7367e4034a77a425aaa7d0795e02b6007329a58a893541c9fd6a4c79c196796b"
    ),
    sd_build!(
        "windows",
        "x86_64",
        Engine::Vulkan,
        "sd-master-2f88688-bin-win-vulkan-x64.zip",
        30_500_000,
        "63e84439c20dde75487a933066318ae01353e9e80ee70e031acad48e857e1cb9"
    ),
    sd_build!(
        "windows",
        "x86_64",
        Engine::Cpu,
        "sd-master-2f88688-bin-win-cpu-x64.zip",
        16_400_000,
        "10fc73b25bd97fb071c6bb6ba2a18e8811e6dd421c32bead98c18c84cd305d7f"
    ),
    sd_build!(
        "macos",
        "aarch64",
        Engine::Metal,
        "sd-master-2f88688-bin-Darwin-macOS-26.6.2-arm64.zip",
        32_900_000,
        "3f229ee34485e5c6b697c05702886fd86a66f386cdba73bf866f585f5d3223ad"
    ),
];

/// The build for this system and engine, falling back to the processor
/// build when there is no graphics build.
pub fn sd_build(os: &str, arch: &str, engine: Engine) -> Option<&'static Build> {
    SD_BUILDS
        .iter()
        .find(|b| b.os == os && b.arch == arch && b.engine == engine)
        .or_else(|| SD_BUILDS.iter().find(|b| b.os == os && b.arch == arch && b.engine == Engine::Cpu))
}

/// What runs a pack's models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    /// stable-diffusion.cpp's `sd-cli`, shared by pictures and clips.
    StableDiffusionCpp,
    /// tract, built into Qassa: nothing more to download.
    BuiltIn,
    /// acestep.cpp (`ace-lm`, then `ace-synth`). It publishes no release
    /// builds to pin yet, so these are empty and the pack is not offered.
    AceStepCpp(&'static [Build]),
}

/// One part of the pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pack {
    pub kind: Kind,
    /// The model's name, as its makers call it (shown with what it made).
    pub model: &'static str,
    /// The weights' licence.
    pub licence: &'static str,
    pub maker: &'static str,
    /// The model's page.
    pub page: &'static str,
    pub runtime: Runtime,
    /// The runtime's name and licence, for the credits.
    pub runtime_name: &'static str,
    /// The other models it runs with (text encoder, image decoder), with
    /// their licences, for the credits ("" when none).
    pub with: &'static str,
    pub files: &'static [ModelFile],
}

impl Pack {
    pub fn model_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.approx_bytes).sum()
    }
}

/// Z-Image-Turbo (Tongyi-MAI, Apache-2.0): 6B, 8 steps, fits 8 GB cards in
/// its 4-bit form (and less with work moved to the processor). Chosen over
/// FLUX.1 schnell (12B plus a 9 GB text encoder) for 8–12 GB cards and
/// processors. Text read by Qwen3 4B (Apache-2.0); pictures decoded by the
/// FLUX VAE (Apache-2.0).
pub const PICTURE_FILES: [ModelFile; 3] = [
    ModelFile {
        file: "z_image_turbo-Q4_K.gguf",
        url: hf!("leejet/Z-Image-Turbo-GGUF", "c61c0e422dc8b541b7548cf33a4ef8302b0f8085", "z_image_turbo-Q4_K.gguf"),
        approx_bytes: 3_864_250_304,
        digest: Digest::Sha256("14b375ab4f226bc5378f68f37e899ef3c2242b8541e61e2bc1aff40976086fbd"),
    },
    ModelFile {
        file: "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        url: hf!("unsloth/Qwen3-4B-Instruct-2507-GGUF", "a06e946bb6b655725eafa393f4a9745d460374c9", "Qwen3-4B-Instruct-2507-Q4_K_M.gguf"),
        approx_bytes: 2_497_281_120,
        digest: Digest::Sha256("3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597"),
    },
    ModelFile {
        file: "ae.safetensors",
        url: hf!("Comfy-Org/z_image_turbo", "6fc90a3b1b653e935a0d175e260736de25b84df5", "split_files/vae/ae.safetensors"),
        approx_bytes: 335_304_388,
        digest: Digest::Sha256("afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38"),
    },
];

/// Wan 2.1 text-to-video 1.3B (Wan-AI, Apache-2.0), with its VAE and the
/// UMT5-XXL text encoder in 4-bit (Apache-2.0).
pub const CLIP_FILES: [ModelFile; 3] = [
    ModelFile {
        file: "wan2.1_t2v_1.3B_fp16.safetensors",
        url: hf!(
            "Comfy-Org/Wan_2.1_ComfyUI_repackaged",
            "d6258323e18f14c60d37899da97ca555f3118259",
            "split_files/diffusion_models/wan2.1_t2v_1.3B_fp16.safetensors"
        ),
        approx_bytes: 2_838_303_560,
        digest: Digest::Sha256("be531024cd9018cb5b48c40cfbb6a6191645b1c792eb8bf4f8c1c6e10f924dc5"),
    },
    ModelFile {
        file: "wan_2.1_vae.safetensors",
        url: hf!("Comfy-Org/Wan_2.1_ComfyUI_repackaged", "d6258323e18f14c60d37899da97ca555f3118259", "split_files/vae/wan_2.1_vae.safetensors"),
        approx_bytes: 253_815_318,
        digest: Digest::Sha256("2fc39d31359a4b0a64f55876d8ff7fa8d780956ae2cb13463b0223e15148976b"),
    },
    ModelFile {
        file: "umt5-xxl-encoder-Q4_K_M.gguf",
        url: hf!("city96/umt5-xxl-encoder-gguf", "b535255bee98c2b0a59ea7c0ae2dcd0c6657b3b7", "umt5-xxl-encoder-Q4_K_M.gguf"),
        approx_bytes: 3_655_145_312,
        digest: Digest::Sha256("17cf97a5bbbc60a646d6105b832b6f657ce904a8a1ad970e4b59df0c67584a40"),
    },
];

/// Depth Anything V2 Small (Apache-2.0; the Base and Large models are
/// non-commercial and not used), 32-bit ONNX, as tract runs it best.
pub const DEPTH_FILES: [ModelFile; 1] = [ModelFile {
    file: "depth-anything-v2-small.onnx",
    url: hf!("onnx-community/depth-anything-v2-small", "4472b7362082ad9968fee890ca0f1e5aca36b93d", "onnx/model.onnx"),
    approx_bytes: 99_060_839,
    digest: Digest::Sha256("afb6a5c28f3b6bf1618c6e43f02073ef9dfdc70e937502d51603e57b0a1df10c"),
}];

/// ACE-Step 1.5 (ACE Studio and StepFun, MIT) as acestep.cpp's GGUF files
/// (MIT): the 0.6B planner, its text encoder, the 2B turbo music model in
/// 4-bit and the sound decoder.
pub const MUSIC_FILES: [ModelFile; 4] = [
    ModelFile {
        file: "acestep-5Hz-lm-0.6B-Q8_0.gguf",
        url: hf!("Serveurperso/ACE-Step-1.5-GGUF", "666ac70204440867d8c01ba4b119cc79c95b370a", "acestep-5Hz-lm-0.6B-Q8_0.gguf"),
        approx_bytes: 709_846_656,
        digest: Digest::Sha256("bdaf9e292d4470f31c19cafeaca1b74936a114667e3a85e5d33b65247e9908ec"),
    },
    ModelFile {
        file: "Qwen3-Embedding-0.6B-Q8_0.gguf",
        url: hf!("Serveurperso/ACE-Step-1.5-GGUF", "666ac70204440867d8c01ba4b119cc79c95b370a", "Qwen3-Embedding-0.6B-Q8_0.gguf"),
        approx_bytes: 784_144_960,
        digest: Digest::Sha256("972f23255e46adfe744a0eb9a0039f3c63988f65753b0968d776e8b27168c321"),
    },
    ModelFile {
        file: "acestep-v15-turbo-Q4_K_M.gguf",
        url: hf!("Serveurperso/ACE-Step-1.5-GGUF", "666ac70204440867d8c01ba4b119cc79c95b370a", "acestep-v15-turbo-Q4_K_M.gguf"),
        approx_bytes: 1_445_710_272,
        digest: Digest::Sha256("55b4d8514850f3d0f82536f37e99673aaf48df802b5ae5b153eea32a2e2daa5e"),
    },
    ModelFile {
        file: "vae-BF16.gguf",
        url: hf!("Serveurperso/ACE-Step-1.5-GGUF", "666ac70204440867d8c01ba4b119cc79c95b370a", "vae-BF16.gguf"),
        approx_bytes: 337_420_928,
        digest: Digest::Sha256("0599862ac5d15cd308e1d2e368373aea6c02e25ebd1737ad4a4562a0901b0ef8"),
    },
];

/// acestep.cpp release builds to pin: none published yet.
pub const ACE_BUILDS: [Build; 0] = [];

pub const PACKS: [Pack; 4] = [
    Pack {
        kind: Kind::Picture,
        model: "Z-Image-Turbo",
        licence: "Apache-2.0",
        maker: "Tongyi-MAI (Alibaba)",
        page: "https://huggingface.co/Tongyi-MAI/Z-Image-Turbo",
        runtime: Runtime::StableDiffusionCpp,
        runtime_name: "stable-diffusion.cpp (MIT)",
        with: "Qwen3-4B-Instruct-2507 text encoder (Apache-2.0), FLUX.1 schnell VAE (Apache-2.0)",
        files: &PICTURE_FILES,
    },
    Pack {
        kind: Kind::Clip,
        model: "Wan 2.1 T2V 1.3B",
        licence: "Apache-2.0",
        maker: "Wan-AI (Alibaba)",
        page: "https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B",
        runtime: Runtime::StableDiffusionCpp,
        runtime_name: "stable-diffusion.cpp (MIT)",
        with: "umt5-xxl text encoder (Apache-2.0), Wan 2.1 VAE (Apache-2.0)",
        files: &CLIP_FILES,
    },
    Pack {
        kind: Kind::Depth,
        model: "Depth Anything V2 Small",
        licence: "Apache-2.0",
        maker: "Depth Anything team (HKU, TikTok)",
        page: "https://huggingface.co/depth-anything/Depth-Anything-V2-Small",
        runtime: Runtime::BuiltIn,
        runtime_name: "tract (MIT/Apache-2.0)",
        with: "",
        files: &DEPTH_FILES,
    },
    Pack {
        kind: Kind::Music,
        model: "ACE-Step 1.5",
        licence: "MIT",
        maker: "ACE Studio and StepFun",
        page: "https://huggingface.co/ACE-Step/Ace-Step1.5",
        runtime: Runtime::AceStepCpp(&ACE_BUILDS),
        runtime_name: "acestep.cpp (MIT)",
        with: "Qwen3-Embedding-0.6B (Apache-2.0)",
        files: &MUSIC_FILES,
    },
];

pub fn pack(kind: Kind) -> &'static Pack {
    PACKS.iter().find(|p| p.kind == kind).expect("every kind has a pack")
}

/// Licences that allow any use, commercial too: the only ones allowed here.
pub const OPEN_LICENCES: [&str; 2] = ["Apache-2.0", "MIT"];

#[cfg(test)]
mod tests {
    use super::*;

    fn is_hex(s: &str, len: usize) -> bool {
        s.len() == len && s.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    }

    #[test]
    fn every_file_is_pinned_to_a_revision_with_its_sha256() {
        let builds = SD_BUILDS.iter().map(|b| &b.file);
        for f in PACKS.iter().flat_map(|p| p.files.iter()).chain(builds) {
            let Digest::Sha256(h) = f.digest else { panic!("{}: SHA-256 for every file", f.file) };
            assert!(is_hex(h, 64), "{}: {h}", f.file);
            assert!(f.approx_bytes > 0, "{}", f.file);
            assert!(f.url.starts_with("https://"), "{}", f.url);
            assert!(!f.url.contains("/resolve/main/") && !f.url.contains("/latest/"), "{}: never a moving branch", f.url);
            if let Some(rest) = f.url.strip_prefix("https://huggingface.co/") {
                let rev = rest.split("/resolve/").nth(1).and_then(|r| r.split('/').next()).unwrap();
                assert!(is_hex(rev, 40), "{}: a full commit, not {rev}", f.url);
            } else {
                assert!(f.url.contains(SD_RELEASE), "{}", f.url);
            }
        }
    }

    #[test]
    fn every_licence_allows_any_use_and_no_rejected_model_is_used() {
        for p in PACKS.iter() {
            assert!(OPEN_LICENCES.contains(&p.licence), "{:?}: {}", p.kind, p.licence);
            assert!(p.runtime_name.contains("MIT") || p.runtime_name.contains("Apache"), "{}", p.runtime_name);
            for f in p.files {
                let u = f.url.to_ascii_lowercase();
                for banned in [
                    "flux.1-dev",
                    "flux1-dev",
                    "depth-anything-v2-base",
                    "depth-anything-v2-large",
                    "musicgen",
                    "ltx-video",
                    "hunyuanvideo",
                    "stable-diffusion-3.5",
                ] {
                    assert!(!u.contains(banned), "{} uses {banned}", f.url);
                }
            }
        }
    }

    #[test]
    fn each_system_gets_a_build_and_falls_back_to_the_processor() {
        assert_eq!(sd_build("linux", "x86_64", Engine::Vulkan).unwrap().engine, Engine::Vulkan);
        assert_eq!(sd_build("linux", "x86_64", Engine::Cpu).unwrap().engine, Engine::Cpu);
        assert_eq!(sd_build("windows", "x86_64", Engine::Vulkan).unwrap().engine, Engine::Vulkan);
        assert_eq!(sd_build("macos", "aarch64", Engine::Metal).unwrap().engine, Engine::Metal);
        // No Metal build for Linux: the processor build.
        assert_eq!(sd_build("linux", "x86_64", Engine::Metal).unwrap().engine, Engine::Cpu);
        assert!(sd_build("linux", "aarch64", Engine::Cpu).is_none());
        assert!(sd_build("macos", "x86_64", Engine::Metal).is_none(), "Intel Macs: no build");
    }

    #[test]
    fn sizes_to_show_before_downloading() {
        let gb = |k| pack(k).model_bytes() as f64 / 1e9;
        assert!((6.0..7.5).contains(&gb(Kind::Picture)), "{}", gb(Kind::Picture));
        assert!((6.0..7.5).contains(&gb(Kind::Clip)), "{}", gb(Kind::Clip));
        assert!(gb(Kind::Depth) < 0.2);
        assert!((3.0..3.5).contains(&gb(Kind::Music)));
        // The music runtime has nothing pinned yet.
        assert!(matches!(pack(Kind::Music).runtime, Runtime::AceStepCpp(b) if b.is_empty()));
    }
}
