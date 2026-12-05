// Builds the AI helper programs (crates/qassa-think, llama.cpp) and puts them
// where Tauri bundles them next to the app:
//   src-tauri/binaries/qassa-think-<target>      runs on the processor
//   src-tauri/binaries/qassa-think-gpu-<target>  runs on the graphics card
// Runs before every `tauri build`. Which graphics path the second helper uses
// (it should match the app's own feature: gpu, gpu-metal or gpu-cuda):
//   macOS          Metal (qassa-think's feature `metal`)
//   QASSA_CUDA=1   CUDA, NVIDIA only (needs the CUDA toolkit)
//   otherwise      Vulkan, when glslc (and on Windows VULKAN_SDK) is there
//   QASSA_THINK_BACKEND=vulkan|metal|cuda picks one by hand; QASSA_THINK_GPU=0 none.
// When it can't be built, the processor helper is copied in its place, so
// the app simply never finds a card.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..", "..");
const target =
  process.env.TAURI_ENV_TARGET_TRIPLE ||
  /host: (\S+)/.exec(execFileSync("rustc", ["-vV"], { encoding: "utf8" }))[1];
const exe = target.includes("windows") ? ".exe" : "";
const out = join(here, "..", "src-tauri", "binaries");
mkdirSync(out, { recursive: true });

// llama.cpp follows Rust's CPU target: aim at AVX2-class x86 (Intel Haswell,
// AMD Zen and newer), like whisper.cpp, not the build machine's own CPU.
const env = { ...process.env };
if (target.startsWith("x86_64") && !env.RUSTFLAGS) env.RUSTFLAGS = "-C target-cpu=x86-64-v3";

/** Builds qassa-think with `features` into its own target folder; returns the program's path. */
function build(features, dir) {
  const args = ["build", "--release", "-p", "qassa-think", "--target", target];
  if (features) args.push("--features", features);
  execFileSync("cargo", args, { cwd: root, stdio: "inherit", env: { ...env, CARGO_TARGET_DIR: join(root, dir) } });
  return join(root, dir, target, "release", `qassa-think${exe}`);
}

const cpu = build(process.env.QASSA_THINK_FEATURES || "", "target");
copyFileSync(cpu, join(out, `qassa-think-${target}${exe}`));

function hasGlslc() {
  try {
    execFileSync("glslc", ["--version"], { stdio: "ignore" });
    return true;
  } catch {
    // The Windows Vulkan SDK may not be on PATH; ggml finds it through VULKAN_SDK.
    return Boolean(env.VULKAN_SDK) && existsSync(join(env.VULKAN_SDK, "Bin", `glslc${exe}`));
  }
}

/** The graphics feature for qassa-think, or "" for none. */
function backend() {
  if (process.env.QASSA_THINK_GPU === "0") return "";
  const asked = (process.env.QASSA_THINK_BACKEND || "").toLowerCase();
  if (["vulkan", "metal", "cuda"].includes(asked)) return asked;
  if (process.env.QASSA_CUDA === "1") return "cuda";
  if (target.includes("apple")) return "metal";
  if (!hasGlslc()) {
    console.warn("No glslc (Vulkan shader compiler): the graphics-card helper is the processor helper.");
    return "";
  }
  if (target.includes("windows") && !env.VULKAN_SDK) {
    console.warn("No VULKAN_SDK (Vulkan SDK): the graphics-card helper is the processor helper.");
    return "";
  }
  return "vulkan";
}

let gpu = cpu;
const feature = backend();
if (feature) {
  try {
    gpu = build(feature, join("target", "gpu"));
  } catch (e) {
    console.warn(`Graphics-card helper (${feature}) did not build (${e.message}); using the processor helper.`);
  }
}
copyFileSync(gpu, join(out, `qassa-think-gpu-${target}${exe}`));
console.log(`AI helpers ready for ${target}${gpu === cpu ? " (processor only)" : ` (processor and graphics card: ${feature})`}`);
