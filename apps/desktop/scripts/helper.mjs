// Builds the AI helper programs (crates/qassa-think, llama.cpp) and puts them
// where Tauri bundles them next to the app:
//   src-tauri/binaries/qassa-think-<target>      runs on the processor
//   src-tauri/binaries/qassa-think-gpu-<target>  runs on the graphics card (Vulkan)
// Runs before every `tauri build`. The graphics-card helper needs the Vulkan
// headers and glslc; without them (or with QASSA_THINK_GPU=0) the processor
// helper is copied in its place, so the app simply never finds a card.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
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
    return false;
  }
}

let gpu = cpu;
const wanted = process.env.QASSA_THINK_GPU !== "0" && !target.includes("apple");
if (wanted && hasGlslc()) {
  try {
    gpu = build("vulkan", join("target", "gpu"));
  } catch (e) {
    console.warn(`Graphics-card helper did not build (${e.message}); using the processor helper.`);
  }
} else if (wanted) {
  console.warn("No glslc (Vulkan shader compiler): the graphics-card helper is the processor helper.");
}
copyFileSync(gpu, join(out, `qassa-think-gpu-${target}${exe}`));
console.log(`AI helpers ready for ${target}${gpu === cpu ? " (processor only)" : " (processor and graphics card)"}`);
