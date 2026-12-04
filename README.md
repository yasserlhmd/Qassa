# Sard

**Sard** (سرد, "narration") is a free and open-source video editor for content creators, with AI that runs on your own computer.

Drop in a talking video and get back a captioned, tightened, vertical clip, then fine-tune it on a real timeline. Arabic and English first.

> Status: early development. Import, edit, play with sound, export MP4 and save projects (v0.1); captions in Arabic and English (v0.2); remove pauses and filler words, and edit the video by deleting words from its text (v0.3); one-click vertical that follows the face, music ducking and voice clean-up (v0.4).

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
crates/sard-engine     an open project: edits, preview compositor, captions, audio mixer, export
crates/sard-speech     speech to timed words with whisper.cpp; model download
crates/sard-director   the AI director: best moments for shorts, titles and hooks; model download
crates/sard-matte      background removal: finds the person in each frame (RVM, tract), mask cache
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

### Captions

Captions are made on the user's computer by whisper.cpp with the
large-v3-turbo model (5-bit, 547 MiB, MIT licence). The model downloads from
Hugging Face the first time someone adds captions and is checked against its
published SHA-1. It is kept in the app data folder under `models/`
(`SARD_MODELS_DIR` overrides). Set `SARD_FAKE_SPEECH=1` to use a stand-in that
needs no model; the end-to-end tests do.

whisper.cpp is built for AVX2-class x86 CPUs, not the build machine's own CPU
(see `.cargo/config.toml`), so builds run on any computer from about 2013 on.

### Editing by text

The **Text** panel shows what is said as a document. Click a word to jump
there; click and Shift+click to select words, then press Delete to cut them out
of the video. **Remove pauses** shortens silences over 0.6 s to 0.3 s of
breathing room, and **Remove filler words** cuts hesitations ("um", "uh", "آآ",
"امم"…), each as one undo step. Words that often carry meaning, like "يعني" or
"like", are left alone. The logic lives in `crates/sard-timeline/src/cuts.rs`.
Pointing at either button marks on the timeline what it would cut, and after
the cut a short note says what changed ("Removed 12 pauses. The video is 8 s
shorter.") with an Undo button.

### Next step

Beside the project name, Sard suggests the one most useful next action (write
down the words, remove pauses, remove filler words, fill the phone screen, find
shorts, export) and does it in one click. It never hides any tool, and ✕ puts
a suggestion away for that video. The order lives in `apps/desktop/src/nextStep.ts`.
The reasons for these choices are in the UX research report.

### Story outline

The **Story** tab in the Text panel splits a talk into a few parts (15 to 60
seconds each, ending at sentence ends and long pauses), each named by its first
words. Click a part to go there; the arrows move it earlier or later. The
picture and the speech move together, music stays put, and the video keeps its
length. Each move is one undo step (`Command::MoveSpan` in
`crates/sard-timeline/src/story.rs`; the parts come from
`crates/sard-director/src/outline.rs`).

### Honest AI labels

Every Shorts suggestion says how sure Sard is (strong pick, worth a look, check
before using), whether the AI or the simple rules picked it, and the checks
behind that: opens with a question or a number, ends on a full sentence, a long
pause inside, may end mid-thought, and so on. The same checks apply whoever
picked it (`assess` in `crates/sard-director/src/moments.rs`).

Only features that run a model are called AI: captions (Whisper), Shorts
picks and hooks (Qwen, or your own service), and background removal (Robust
Video Matting). The story outline, removing pauses and fillers, quick picks
and the Look's *Auto fix* are simple rules and are not labelled AI.

### AI models and your own key

**AI models** on the home screen shows what each AI job uses, what is
downloaded and how big it is, and deletes a model to free space (it comes back
on next use). Captions and Shorts each have a lighter choice for computers with
little memory: Whisper small (190 MB) and Qwen3-1.7B (1.1 GB). Under 11.5 GB of
memory the lighter ones are chosen until the person picks.

Shorts can also use **your own AI service**: any address that speaks the OpenAI
chat format (OpenRouter, OpenAI, Gemini, Groq, DeepSeek, or Ollama and LM
Studio on the same computer). Only the transcript text is sent, the answer gets
the same checks as the built-in model's, and the key is kept in the system
keychain (Secret Service on Linux, Keychain on macOS, Credential Manager on
Windows). Sound and picture never leave the computer, and Sard runs no servers.

### Graphics card

Builds made with `--features gpu` (the Linux test builds) run captions and
Shorts on the graphics card through Vulkan: NVIDIA, AMD and Intel. Captions
use whisper.cpp's Vulkan backend inside the app; Shorts use a second helper,
`sard-think-gpu`. If the card can't be used (no driver, too little memory), Sard
quietly does the work on the processor. `SARD_NO_GPU=1` keeps everything on the
processor. Building it needs the Vulkan headers and `glslc`
(`sudo apt install libvulkan-dev glslc` or `sudo pacman -S vulkan-headers shaderc`).

### First-click test

Press **Ctrl+Shift+T** in the editor to run the first-click test: eight short
tasks with no button names, a clear layer that notes where each first click
lands without changing the video, a score at the end, and a result file in
`Videos/Sard/click-tests/`. Any task under 80% right points at a screen to fix.

### Ready for Reels

- **Vertical** makes the frame 9:16 and has every clip fill it, following the
  speaker's face (SeetaFace frontal detector through the pure-Rust `rustface`;
  the 1.2 MB model is built in, BSD licence in
  `crates/sard-engine/assets/models/`). The frame holds still while the face
  stays near the middle and pans when it moves away.
- **Clean up voice** (in the Volume popover) plays a cleaned copy of the sound:
  RNNoise noise removal (`nnnoiseless`, model built in) and loudness levelled to
  -16 LUFS (EBU R128). Copies are made once in the background and kept in the
  app's cache folder; export makes any that are missing.
- **Quieter while someone talks** (for clips on a music track) ducks the music
  about 10 dB under speech on the other tracks, holding through short gaps.

### Shorts (the AI director)

The **Shorts** panel finds the moments of a long talking video that work as
shorts on their own (20 to 60 seconds, a strong opening line, a finished
thought) and suggests a title and an on-screen hook for each. **Make this
short** saves that part as a new video in the library, takes out the pauses and
makes it vertical, following the face, and puts its hook on screen for the
first three seconds. The long video is kept as it was.

- **Find shorts with AI** asks Qwen3-4B (4-bit GGUF, 2.5 GB, Apache-2.0) through
  llama.cpp. The model downloads the first time, is checked against its
  SHA-256 and kept next to the speech model. The answer is held to a JSON
  grammar and checked against the transcript (real sentences, right length, no
  overlaps). Long videos are read in parts of about 3,000 words.
- **Quick picks** scores the transcript with simple rules (questions, numbers,
  hook words, pace, length). Instant and offline; it also fills in when the
  model suggests fewer moments than asked.

The model runs in a separate program, `sard-think`, so llama.cpp's copy of
ggml never meets whisper.cpp's inside the app and its memory is freed when it
finishes. `apps/desktop/scripts/helper.mjs` builds it for AVX2-class CPUs and
puts it where Tauri bundles it; `pnpm tauri build` runs it first. For a plain
`cargo build` of the app, run `node apps/desktop/scripts/helper.mjs` once.
Set `SARD_FAKE_THINK=1` to answer with the simple rules as if the model were
there (the end-to-end tests do), and `SARD_THINK_HELPER` to point at another
helper.

### Titles

The **Titles** panel puts words on the video for a few seconds at the
playhead: a **Hook** (big outlined words near the top), a **Banner** (on a box
in the brand colour, in the middle) or a **Note** (small, on a dark box). They
fade in and out, keep clear of the captions, show as flags along the top of
the timeline, and are drawn by the same code in the preview and the export.
When pauses, words or parts are cut, each title moves with the picture it
starts on.

### Brand kit

**Your brand** (on the home screen and in the Titles panel) holds a logo, a
name or handle, a corner and a colour. It is set once and added to every new
video; one switch hides the logo and name on a single video. The colour lights
up the spoken word in captions and fills banners. The logo is copied into the
app's settings folder, so moving the original file does not break old videos.
On tall videos the bottom corners sit above the buttons social apps draw there.

### Templates

**New video** offers starting looks before the plain shapes: *Talking short*
(tall, big words that light up), *YouTube lesson* (wide, calm boxed
captions), *Vlog story* (tall, yellow captions) and *Quote post* (square,
large words in the middle). Each sets the shape and caption look; the brand
kit comes along as with any new video.

### Transitions and speed

Where one clip runs straight into the next, a small diamond sits on the cut.
Click it to choose *Cut*, *Fade* or *Dip to black* and a length (short,
medium, long), or put the same transition on every cut. Transitions are
centred on the cut, so they need no extra footage: when a file has no more
picture the edge frame is held, and its sound fades. Picture and sound change
together (sound crosses over with equal power).

**Speed** plays the selected clips from 0.5x to 3x (the engine allows 0.25x
to 4x). The clip keeps the same part of the file, so it gets shorter or
longer, and later clips on the track move to keep the gaps. Voices keep their
pitch: the sound is re-timed with waveform-similarity overlap-add (WSOLA) in
small grains placed from the clip start, so playback and export sound the
same.

### Music

The **Music** button writes original music for this video, on this computer,
in about a second. Pick a mood (calm, chill, upbeat, inspiring, Arabic with
oud and darbuka in maqam Hijaz, or drums), listen, and ask for another take
as often as you like. The piece is written for the video's exact length: the
tempo is nudged so whole bars fit, and it ends on the last frame instead of
being cut off. It goes on its own "Music" track at a low volume that dips
under speech. A new take replaces the old one in one undo step.

Every note is made by code in `crates/sard-music` (simple synthesisers and
drum sounds, no samples), so there is nothing to license and no copyright
claim can match it.

### Motion

**Motion** zooms, moves or fades the clip under the playhead (or the one you
selected). Presets do it in one click: slow zoom in or out, punch in at the
playhead, pan left or right, fade in or out (a fade keeps any zoom already
there). For anything else, move the playhead and change Zoom, Left / right,
Up / down or Solid: that adds a moment there, and the picture glides between
moments with an eased, even-feeling zoom. Moments show as small diamonds on
the clip, and stay on the same picture when the clip is cut, trimmed or sped
up.

### Stickers

In the Titles panel, pick an emoji and it lands at the playhead for 3 s, in
the upper right where it rarely covers a face. Drag it on the video to move
it, pull its corner to resize it, and press Delete (or ✕) to take it off.
Above the full set, *Fits what you're saying here* shows stickers that match
the words spoken around the playhead, in English and Arabic. Stickers pop in
just before their start, so they are whole on the word they go with, fade out
at the end, and follow the picture when parts are cut. The engine draws them
from SVG with resvg, so export is sharp at any size.

### Look

**Look** changes the colours of the selected clips, or the whole video when
none is selected. Eight choices are drawn on your own frame under the
playhead, so you pick by seeing: *Original*, *Auto fix*, *Warm*, *Cool*,
*Vivid*, *Soft*, *Film* and *B&W*. *Auto fix* measures each clip's middle
frame and gently corrects exposure, colour cast and flatness; pictures that
are fine already are left almost alone. Four sliders (Light, Contrast,
Colour, Warmth) fine-tune; double-click one to set it back. Every choice is
one undo step, and preview and export use the same code (one lookup table per
channel plus a saturation mix).

### Background

**Background** keeps the person and changes what is behind them: *Blur*, a
colour, or a picture. It works on the selected clips, or the whole video when
none is selected, and is one undo step.

The person is found by Robust Video Matting (MobileNetV3, GPL-3.0, by Peter
Lin et al.), run on the computer with tract, a pure-Rust ONNX runtime. The
model (15 MB) downloads from the project's GitHub release the first time and
is checked by SHA-256; after that it works offline. Finding the person runs in
the background once per file, about a few frames a second, and is kept as a
mask track in the cache folder (`masks/`), so the preview and export only read
it. Export waits until every mask is made. `SARD_MATTE_MODEL` points at a
model file to use instead (tests).

### Bad takes

**Remove bad takes** (in the Text panel and as a next step) finds lines said
more than once and keeps the last try: false starts ("So today. So today we
will..."), sentences said again almost word for word, and short stumbles
("the the"). A finished sentence only counts when it is repeated nearly
exactly, so two different sentences that start alike are kept. One undo step.

### Basics

- **Crop** crops to a shape (free, 9:16, 1:1, 4:5, 16:9), turns by 90 degrees
  and mirrors the selected clips (or all of them). One undo step.
- **Freeze frame** (Shift+F) holds the frame at the playhead for 2 seconds as a
  still picture and moves the rest of the video along.
- **Pictures:** adding two or more pictures offers a **slideshow**: they are put
  in a row with a slow zoom and a fade between them.
- **Voice-over** (R) counts 3-2-1, shows the microphone level, and puts the
  recording on a "Voice-over" track at the playhead. `SARD_FAKE_MIC=1` records
  a hum instead (tests).
- **Markers** (M) mark a moment on the ruler; click one to add a note.
  `[` and `]` jump between markers and cuts.
- **Full screen** (F) and the **shortcuts list** (?) are in the More menu.

### Ask Sard

**Ask Sard** (top bar) is a chat panel: type what you want in English or
Arabic ("remove the pauses, make it vertical and add Arabic captions"). Sard
shows the steps it understood, then does them one by one with the same edits
the buttons make, so every step is a normal undo step and **Undo all** undoes
the request in one click (only while nothing else changed). Each step says what
happened ("4 found and removed", "Sard needs to listen first"), and the parts
Sard can't do are shown, not guessed.

Requests are read first by simple rules (keywords in both languages, in
`crates/sard-director/src/chat.rs`); the answer is labelled "Understood with
simple rules". Only when part of a request is not understood does Sard ask a
language model: your own AI service if you added one, else the downloaded Qwen
model on the computer, held to a grammar so it can only answer with known
steps. Only the request text is sent. With `SARD_FAKE_THINK=1` only the rules
are used (tests).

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
| Ctrl+Shift+T | First-click test |
| Shift+F | Freeze frame |
| R | Record a voice-over |
| M | Add a marker |
| [ / ] | Previous / next marker or cut |
| F | Full screen preview |
| ? | Shortcuts list |

Builds for Linux, Windows and macOS are made by GitHub Actions on every push (see `.github/workflows/build.yml`).

## Licence

GPL-3.0-or-later. See [LICENSE](LICENSE).

Bundled font: Cairo ExtraBold by The Cairo Project Authors, under the SIL
Open Font License 1.1 (`crates/sard-engine/assets/fonts/Cairo-OFL.txt`). It is
used to draw captions so they look the same on every computer.

Bundled stickers: Twemoji by Twitter, Inc and other contributors, under
CC-BY 4.0 (`crates/sard-engine/assets/emoji/LICENSE-GRAPHICS.txt`,
https://github.com/jdecked/twemoji).
