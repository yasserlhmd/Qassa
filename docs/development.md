# Build Sard from source

For people who want to build or change Sard. To just use it, see [Install](INSTALL.md).

## Repository layout

```
crates/sard-timeline   project document, edit operations, undo (no media dependencies)
crates/sard-media      FFmpeg: probe files, decode video and audio, write MP4
crates/sard-engine     an open project: edits, preview compositor, captions, audio mixer, export
crates/sard-speech     speech to timed words with whisper.cpp; model download
crates/sard-director   the AI director: best moments for shorts, titles and hooks; model download
crates/sard-matte      background removal: finds the person in each frame (RVM, tract), mask cache
crates/sard-music      original music per mood, written by code to fit the video length
crates/sard-think      helper program that runs the language model (llama.cpp) in its own process
apps/desktop           Tauri 2 desktop app (React + TypeScript UI in src/, Rust shell in src-tauri/)
```

## Development

Needs Rust (stable), Node 22 with pnpm, and FFmpeg 6 or newer with its development files.

On Ubuntu / Kubuntu 24.04 or newer:

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf clang pkg-config \
  libavcodec-dev libavformat-dev libavutil-dev libswscale-dev libswresample-dev \
  libavfilter-dev libavdevice-dev libasound2-dev cmake ffmpeg
```

On Arch / CachyOS:

```sh
sudo pacman -S --needed webkit2gtk-4.1 gtk3 librsvg patchelf clang cmake pkgconf ffmpeg alsa-lib nodejs pnpm
```

Then:

```sh
cargo test --workspace --exclude sard-desktop   # engine tests (they call the ffmpeg command to make test clips)
cd apps/desktop && pnpm install && pnpm tauri dev
```


### Tests

```sh
cargo test --workspace --exclude sard-desktop   # engine tests
cd apps/desktop
pnpm test                                       # interface unit tests (Vitest)
pnpm e2e                                        # end-to-end tests of the real app
```

The end-to-end tests run the real app with stand-ins for the AI models and the
microphone, so they need no downloads:

| Variable | What it does |
|---|---|
| `SARD_FAKE_SPEECH=1` | Stand-in transcriber instead of Whisper |
| `SARD_FAKE_THINK=1` | Simple rules instead of the Qwen model (Shorts, Ask Sard) |
| `SARD_FAKE_MIC=1` | Records a hum instead of the microphone |
| `SARD_PROJECTS_DIR` | Use another folder for projects and settings |
| `SARD_MODELS_DIR` | Use another folder for AI models |
| `SARD_MATTE_MODEL` | Path to a background-removal model file |
| `SARD_THINK_HELPER` | Path to another `sard-think` helper |
| `SARD_NO_GPU=1` | Keep all AI on the processor |

### Builds with graphics-card AI

Linux test builds use `--features gpu` (Vulkan). That needs the Vulkan headers
and `glslc`: `sudo apt install libvulkan-dev glslc` or
`sudo pacman -S vulkan-headers shaderc`.

### Release builds

```sh
cd apps/desktop
pnpm tauri build            # builds the sard-think helper first, then AppImage, .deb
```

GitHub Actions (`.github/workflows/build.yml`) runs the tests and makes test
builds for Linux, Windows and macOS on every push to `main`. The Flatpak
manifest is `apps/desktop/flatpak/org.sard.editor.yml`.

> ⚠️ The GitHub workflow has not run yet (the repository is not on GitHub yet), and the Windows and macOS jobs are untested.
