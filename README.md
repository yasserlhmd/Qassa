# Sard

**Sard** (سرد, "narration") is a free and open-source video editor for content creators, with AI that runs on your own computer.

Drop in a talking video and get back a captioned, tightened, vertical clip, then fine-tune it on a real timeline. Arabic and English first.

> Status: early development. Nothing to install yet.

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
```

## Development

```sh
cargo test
```

## Licence

GPL-3.0-or-later. See [LICENSE](LICENSE).
