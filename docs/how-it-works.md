# How Qassa works inside

Technical notes for developers and curious users: which models and rules each feature uses, and where the code lives. For using the features, see the [tutorials](README.md#tutorials).

## Design

- **Engine:** Rust. One engine for desktop, web (WebAssembly), mobile and servers.
- **Interface:** React + TypeScript in a Tauri 2 desktop app.
- **AI:** 100% open models running locally (whisper.cpp, Silero VAD, llama.cpp + Qwen, and more). No account, no cloud.
- **Project format:** a JSON timeline changed only through typed, validated, undoable operations. The UI and the AI assistant use the same operations. See [`crates/qassa-timeline`](../crates/qassa-timeline).


## Features

### Captions

Captions are made on the user's computer by whisper.cpp with the
large-v3-turbo model (5-bit, 547 MiB, MIT licence). The model downloads from
Hugging Face the first time someone adds captions and is checked against its
published SHA-1. It is kept in the app data folder under `models/`
(`QASSA_MODELS_DIR` overrides). Set `QASSA_FAKE_SPEECH=1` to use a stand-in that
needs no model; the end-to-end tests do.

whisper.cpp is built for AVX2-class x86 CPUs, not the build machine's own CPU
(see `.cargo/config.toml`), so builds run on any computer from about 2013 on.

### Editing by text

The **Text** panel shows what is said as a document. Click a word to jump
there; click and Shift+click to select words, then press Delete to cut them out
of the video. **Remove pauses** shortens silences over 0.6 s to 0.3 s of
breathing room, and **Remove filler words** cuts hesitations ("um", "uh", "آآ",
"امم"…), each as one undo step. Words that often carry meaning, like "يعني" or
"like", are left alone. The logic lives in `crates/qassa-timeline/src/cuts.rs`.
Pointing at either button marks on the timeline what it would cut, and after
the cut a short note says what changed ("Removed 12 pauses. The video is 8 s
shorter.") with an Undo button.

### Next step

Beside the project name, Qassa suggests the one most useful next action (write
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
`crates/qassa-timeline/src/story.rs`; the parts come from
`crates/qassa-director/src/outline.rs`).

### Honest AI labels

Every Shorts suggestion says how sure Qassa is (strong pick, worth a look, check
before using), whether the AI or the simple rules picked it, and the checks
behind that: opens with a question or a number, ends on a full sentence, a long
pause inside, may end mid-thought, and so on. The same checks apply whoever
picked it (`assess` in `crates/qassa-director/src/moments.rs`).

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
Windows). Sound and picture never leave the computer, and Qassa runs no servers.

### Graphics card

Builds made with `--features gpu` (Linux and Windows) run captions and
Shorts on the graphics card through Vulkan: NVIDIA, AMD and Intel. Mac builds
use `--features gpu-metal` (Metal), and an optional `--features gpu-cuda` build
uses CUDA on NVIDIA cards. Captions use whisper.cpp's graphics backend inside the app; Shorts use a second helper,
`qassa-think-gpu`. If the card can't be used (no driver, too little memory), Qassa
quietly does the work on the processor. `QASSA_NO_GPU=1` keeps everything on the
processor. Building it needs the Vulkan headers and `glslc`
(`sudo apt install libvulkan-dev glslc` or `sudo pacman -S vulkan-headers shaderc`).

### First-click test

Press **Ctrl+Shift+T** in the editor to run the first-click test: eight short
tasks with no button names, a clear layer that notes where each first click
lands without changing the video, a score at the end, and a result file in
`Videos/Qassa/click-tests/`. Any task under 80% right points at a screen to fix.

### Ready for Reels

- **Vertical** makes the frame 9:16 and has every clip fill it, following the
  speaker's face (SeetaFace frontal detector through the pure-Rust `rustface`;
  the 1.2 MB model is built in, BSD licence in
  `crates/qassa-engine/assets/models/`). The frame holds still while the face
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

The model runs in a separate program, `qassa-think`, so llama.cpp's copy of
ggml never meets whisper.cpp's inside the app and its memory is freed when it
finishes. `apps/desktop/scripts/helper.mjs` builds it for AVX2-class CPUs and
puts it where Tauri bundles it; `pnpm tauri build` runs it first. For a plain
`cargo build` of the app, run `node apps/desktop/scripts/helper.mjs` once.
Set `QASSA_FAKE_THINK=1` to answer with the simple rules as if the model were
there (the end-to-end tests do), and `QASSA_THINK_HELPER` to point at another
helper.

### Titles

The **Titles** panel puts words on the video for a few seconds at the
playhead: a **Hook** (big outlined words near the top), a **Banner** (on a box
in the brand colour, in the middle), a **Note** (small, on a dark box) or
**Big words** (very large in the middle, for a card that is only words). They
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

Every note is made by code in `crates/qassa-music` (simple synthesisers and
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
it. Export waits until every mask is made. `QASSA_MATTE_MODEL` points at a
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
  recording on a "Voice-over" track at the playhead. `QASSA_FAKE_MIC=1` records
  a hum instead (tests).
- **Markers** (M) mark a moment on the ruler; click one to add a note.
  `[` and `]` jump between markers and cuts.
- **Full screen** (F) and the **shortcuts list** (?) are in the More menu.

### Ask Qassa

**Ask Qassa** (top bar) is a chat panel: type what you want in English or
Arabic ("remove the pauses, make it vertical and add Arabic captions"). Qassa
shows the steps it understood, then does them one by one with the same edits
the buttons make, so every step is a normal undo step and **Undo all** undoes
the request in one click (only while nothing else changed). Each step says what
happened ("4 found and removed", "Qassa needs to listen first"), and the parts
Qassa can't do are shown, not guessed.

Requests are read first by simple rules (keywords in both languages, in
`crates/qassa-director/src/chat.rs`); the answer is labelled "Understood with
simple rules". Only when part of a request is not understood does Qassa ask a
language model: your own AI service if you added one, else the downloaded Qwen
model on the computer, held to a grammar so it can only answer with known
steps. Only the request text is sent. With `QASSA_FAKE_THINK=1` only the rules
are used (tests).


### Make it ready and auto zooms

**Make it ready** in Ask Qassa runs the usual routine for a talking video as one
request: remove bad takes, pauses and filler words, make it vertical, add
punch-in zooms, captions, a hook title and music (`ready_steps` in
`crates/qassa-director/src/chat.rs`). Each step is a normal undo step, and
**Undo all** takes back the whole request.

The punch-in zooms are found from the words alone (numbers, questions and
strong words), at least 3.5 s apart, pushing in 15% (`crates/qassa-timeline/src/zooms.rs`).
They are simple rules, not AI.


### Your voice

**Your voice** (Home, Settings) makes a copy of the person's own voice, on this
computer only (`crates/qassa-clone`, `apps/desktop/src-tauri/src/myvoice.rs`).

- **Consent first.** The person reads a sentence that says they agree, with a
  random four-digit code shown only at that moment. Whisper must hear the code
  (digits, Arabic-Indic digits or number words in either language) and at least
  half of the sentence. Another person's voice needs that person to read their
  own sentence the same way, naming who may use it. Only the microphone is
  used: there is no way to copy a voice from a file.
- **The reading.** About a minute of a script made for the purpose (Gulf
  Arabic or English), read from a scrolling prompter. At least 40% of the script
  must be heard, so the voice is made from the person reading now.
- **The models.** Reading text in the voice uses Audar-TTS V1 Flash (AudarAI
  Open License v1.0, commercial use allowed) through the same llama.cpp helper as
  Shorts, with the NeuCodec codec: the DistillNeuCodec encoder (Apache-2.0) and
  the NeuCodec ONNX decoder (Apache-2.0), run with tract. Changing a reading into
  another consented voice uses the OpenVoice V2 tone converter (MIT, ONNX). All
  download on first use, with the size shown first, into `models/voice-maker`.
  `QASSA_MODEL_MIRROR` replaces `https://huggingface.co/` in their addresses.
- **Kept local.** Voices live in the app data folder under `voices/profiles`,
  one folder each with the consent recording, and can be deleted. They go to
  other computers only when **Also keep my voices on my other computers** is on.
- **Marked as AI.** Every file made with a copied voice (read aloud, a fixed
  word, a changed voice) is marked in the project (`aiMade`), and the
  ready-to-post check asks for the platforms' AI label.

**Read in my voice** is offered in Read text aloud and in Make a video from an
idea; if the voice can't read, a computer voice of the text's language reads
instead and the person is told. **Word notes** (how to say names, brands and
dialect words) are applied before any voice reads, and help Whisper and the
captions spell those words. **Fix this word** in the text panel replaces one to
three words: say them again into the microphone, or let your voice say them. The
new sound is matched in loudness and blended in with short fades, one undo step.
**Change voice** (More menu) turns your speech in a clip into another person's
consented voice.


### Your presenter

**Match lips to new words** (More menu, on a selected talking clip) fixes a
sentence without filming again: new words are made by **Read in my voice**,
recorded, or taken from the sound already under the clip, and the lips in that
stretch are moved to match them (`crates/qassa-presenter`,
`apps/desktop/src-tauri/src/presenter.rs`). The result goes on a "Lip sync"
video track above the clip, the new words on a voice-over track, and the
original sound of that stretch is turned down: one undo step.

- **Consent first, for faces too.** In **Your presenter** (Home, Settings) each
  person reads a sentence on camera saying they agree, with a random four-digit
  code shown only then (the same check as Your voice). The take must show one
  steady face. Qassa keeps a few face fingerprints from it, made with SFace
  (Apache-2.0, ONNX, run with tract) on faces found by the SeetaFace detector.
- **Only that face.** Before any work, faces in the chosen clip are compared with
  the person's fingerprints. A different face is refused, and so is a face Qassa
  is unsure about. There is no way to animate a photo or video of someone who
  did not record their own consent take.
- **The Presenter pack.** Moving lips needs MuseTalk 1.5 (MIT) with its
  Stable Diffusion VAE (MIT) and Whisper tiny audio features (MIT), run by a
  small Python helper. It is an optional download: Qassa first says whether this
  computer can run it and how long a minute of video takes, from the device
  check, and shows the download and disk size. It installs into the app data
  folder (`presenter/pack`) with a pinned `uv`, a pinned Python 3.10, a lockfile
  with hashes, and PyTorch for NVIDIA (CUDA) or AMD (ROCm, Linux, best effort).
  Without a graphics card that can run it, nothing is offered. Remove it any
  time from More options.
- **The helper.** Qassa talks to it over its standard input and output, one JSON
  message per line (`crates/qassa-presenter/src/protocol.rs`, versioned), with
  progress and cancel. Qassa finds the faces and sends their boxes, so the
  helper does no face detection of its own.
- **Talking photo.** The same protocol carries a photo mode for a later pack
  (EchoMimicV3-Flash, Apache-2.0). It is off by default and needs a graphics
  card with 12 GB or more; the current pack answers that it isn't included yet.
- **Marked as AI.** Every result is marked in the project (`aiMade`, kind
  `lipSync` or `talkingPhoto`); the ready-to-post check asks for the platforms'
  AI label, and a small "Made with AI" tag is added by default.
