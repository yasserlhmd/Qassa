# Qassa in the browser

A preview of Qassa that runs in a web browser, so people can try it with
nothing to install: **https://yasserlhmd.github.io/Qassa/app/**

It is the first step of the full web version, not a separate app. The
screens are the desktop's own React screens, and the editing, drawing and
sound mixing are the desktop's own Rust engine, compiled to WebAssembly.
Only the parts that touch the computer (opening files, saving, playing
sound, encoding the video) have a browser version. There is still no
server: files are opened in the page and never uploaded.

## What works

- Start a video (all shapes and looks), add clips, photos and music (picker
  or drag and drop).
- The real preview: cuts, text, titles, stickers, colour and looks,
  transitions, layouts, motion are drawn by the same engine as the desktop.
- Play with sound (the engine's own mix), undo and redo.
- The chat: the opening screen, the chat beside the video, and the edits the
  engine makes by itself (vertical, music, titles, looks, speed, transitions,
  zooms, fades and more). Requests are read by word rules, in English and
  Arabic. What needs the desktop's AI is said in the plan.
- A video from one sentence: Qassa asks, writes the script and lays it out as
  text cards with no voice yet.
- Clip check after import and the ready-to-post check before export.
- Export an MP4 (H.264 with AAC or Opus sound) with the browser's encoder
  (WebCodecs). It is downloaded.
- Videos and the files they use are kept in the browser (IndexedDB) and
  open again after the page is closed.

## What stays in the desktop app for now

Heavy on-device AI (copied voices, the presenter, 3D characters, the AI
pack, read aloud), the microphone and screen recorders, sync between
devices and free stock. Their buttons are hidden in the browser
(`DESKTOP_FOR_NOW` in `src/platform.ts`); anything else the browser does
not answer yet says "this works in the desktop app".

Browsers: recent Chrome and Edge work best, Firefox works, Safari is the
weakest. Long or 4K videos are slow: the engine draws on the processor.

## How it is built

| Part | Where | What it does |
|---|---|---|
| Media layer, browser side | `crates/qassa-media/src/web.rs` | The same names as the FFmpeg side. The page hands it the pictures and sound it decoded; a picture asked for but missing is drawn black and listed, the page fetches it and the frame is drawn again. |
| Engine for the browser | `crates/qassa-web` | Wraps the engine (`Session`, `Exporter`) for JavaScript with wasm-bindgen. Empty on computers and phones. |
| Platform layer | `apps/desktop/src/web` | Stands in for Tauri's bridge (`window.__TAURI_INTERNALS__`), so every `invoke`, event, file dialog and link works unchanged. `commands.ts` answers the commands; `media.ts` decodes files with the browser's video and audio tools; `player.ts` plays the engine's mix with Web Audio; `exporter.ts` encodes with WebCodecs and writes the MP4 with mp4-muxer (MIT); `store.ts` keeps projects and files in IndexedDB. |
| Entry | `apps/desktop/web.html`, `src/web/boot.ts` | Installs the bridge, marks the page as the preview, then starts the same `main.tsx`. |

Build it: `scripts/build-web.sh` (needs `rustup target add
wasm32-unknown-unknown` and `wasm-bindgen-cli` at the version in
`Cargo.lock`; `QASSA_WASM_OPT=1` also runs `wasm-opt` for a smaller download, with a recent binaryen only). Try it:
`cd apps/desktop && pnpm dev:web`, or serve `apps/desktop/dist-web`.

Tests: `cargo test -p qassa-web --target wasm32-unknown-unknown` (the
engine's browser side, in Node) and `pnpm e2e:web` (make, edit by chat, export and
reopen a video in Chromium, and a video from one sentence). `.github/workflows/web.yml` runs both and, on
main, publishes to the `app/` folder of the gh-pages branch.

## Screen sizes

A window narrower than 820 px (or a short, sideways phone) gets the phone layout, also on a computer. `e2e/web.sizes.e2e.mjs` checks 15 sizes (phones upright and sideways, folded phone, tablets, laptops, a big screen, and Arabic): from a new video to "Your video is ready", the buttons that move forward must be on screen and not covered.

## Next (roadmap: web-2, then web-3)

1. **web-2, the everyday tools:** captions from speech in the browser
   (Whisper on WebGPU), Ask Qassa with your own key, No filming scenes,
   voice-over from the microphone, faster export (decoding with WebCodecs
   instead of seeking), install as an app and work offline.
2. **web-3, full Qassa on the web:** on-device AI on WebGPU where it fits,
   Your devices sync in the browser, phone browsers, direct posting and
   plugins.
