// Builds the AI helper program (crates/sard-think, llama.cpp) and puts it
// where Tauri bundles it next to the app: src-tauri/binaries/sard-think-<target>.
// Runs before every `tauri build`. SARD_THINK_FEATURES=vulkan adds GPU support.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..", "..");
const target =
  process.env.TAURI_ENV_TARGET_TRIPLE ||
  /host: (\S+)/.exec(execFileSync("rustc", ["-vV"], { encoding: "utf8" }))[1];
const args = ["build", "--release", "-p", "sard-think", "--target", target];
if (process.env.SARD_THINK_FEATURES) args.push("--features", process.env.SARD_THINK_FEATURES);
// llama.cpp follows Rust's CPU target: aim at AVX2-class x86 (Intel Haswell,
// AMD Zen and newer), like whisper.cpp, not the build machine's own CPU.
const env = { ...process.env };
if (target.startsWith("x86_64") && !env.RUSTFLAGS) env.RUSTFLAGS = "-C target-cpu=x86-64-v3";
execFileSync("cargo", args, { cwd: root, stdio: "inherit", env });
const exe = target.includes("windows") ? ".exe" : "";
const out = join(here, "..", "src-tauri", "binaries");
mkdirSync(out, { recursive: true });
copyFileSync(join(root, "target", target, "release", `sard-think${exe}`), join(out, `sard-think-${target}${exe}`));
console.log(`AI helper ready for ${target}`);
