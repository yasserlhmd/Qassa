# Sard

**Sard** (سرد, "narration") is a free and open-source video editor for content creators, with AI that runs on your own computer.

Drop in a talking video and get back a captioned, tightened, vertical clip, then fine-tune it on a real timeline. Arabic and English first.

> Status: early development. v0.1 is nearly ready: import, edit, play with sound, export MP4, save projects.

## Plan

| Release | Goal |
| --- | --- |
| v0.1 | It plays and cuts: import, timeline, trim/split, preview, export MP4 |
| v0.2 | Auto captions in Arabic and English, styled, right-to-left done right |
| v0.3 | Auto cut: remove silences and filler words, edit by text |
| v0.4 | Ready for Reels: one-click 9:16 with face tracking, music ducking, voice cleanup |
| v0.5 | AI director: find highlights, cut shorts, suggest hooks and titles |
| v1.0 | Creator release: templates, brand kit, background removal, Arabic UI |

## Design

- **Engine:** Rust. One engine for desktop, web (WebAssembly), mobile and servers.
- **Interface:** React + TypeScript in a Tauri 2 desktop app.
- **AI:** 100% open models running locally (whisper.cpp, Silero VAD, llama.cpp + Qwen, and more). No account, no cloud.
- **Project format:** a JSON timeline changed only through typed, validated, undoable operations. The UI and the AI assistant use the same operations. See [`crates/sard-timeline`](crates/sard-timeline).

## Repository layout

```
crates/sard-timeline   project document, edit operations, undo (no media dependencies)
crates/sard-media      FFmpeg: probe files, decode video and audio, write MP4
crates/sard-engine     an open project: edits, preview compositor, audio mixer, export
apps/desktop           Tauri 2 desktop app (React + TypeScript UI in src/, Rust shell in src-tauri/)
```

## Development

Needs Rust (stable), Node 22 with pnpm, and FFmpeg 6 or newer with its development files.

On Ubuntu / Kubuntu 24.04 or newer:

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf clang pkg-config \
  libavcodec-dev libavformat-dev libavutil-dev libswscale-dev libswresample-dev \
  libavfilter-dev libavdevice-dev libasound2-dev ffmpeg
```

On Arch / CachyOS:

```sh
sudo pacman -S --needed webkit2gtk-4.1 gtk3 librsvg patchelf clang pkgconf ffmpeg alsa-lib nodejs pnpm
```

Then:

```sh
cargo test --workspace --exclude sard-desktop   # engine tests (they call the ffmpeg command to make test clips)
cd apps/desktop && pnpm install && pnpm tauri dev
```

### Keys

| Key | Action |
| --- | --- |
| Space | Play / pause |
| S | Split at the playhead |
| Delete | Delete and close the gap (Shift+Delete leaves the gap) |
| Ctrl+Z / Ctrl+Shift+Z | Undo / redo |
| Left / Right | One frame back / forward (with Shift: one second) |
| + / - | Zoom the timeline |
| Ctrl+N / Ctrl+O / Ctrl+S | New / open / save project |

Builds for Linux, Windows and macOS are made by GitHub Actions on every push (see `.github/workflows/build.yml`).

## Licence

GPL-3.0-or-later. See [LICENSE](LICENSE).

Bundled font: Cairo ExtraBold by The Cairo Project Authors, under the SIL
Open Font License 1.1 (`crates/sard-engine/assets/fonts/Cairo-OFL.txt`). It is
used to draw captions so they look the same on every computer.
