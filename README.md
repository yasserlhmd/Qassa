<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/brand/logo-on-dark.png">
    <img src="docs/images/brand/logo-on-light.png" alt="Qassa · قصّة" width="420">
  </picture>
</h1>

**Make videos people want to watch.**

Qassa (قصّة, "story") is a free video editor for content creators who have never used a video editor. Drop in a talking video and Qassa helps you turn it into a tight, captioned, vertical clip for Reels, TikTok or Shorts. Then fine-tune it on a simple timeline.

- **Arabic and English**, both in the app and in captions, with right-to-left done properly.
- **AI that runs on your own computer.** No account, no upload, no subscription. It works offline after a one-time model download.
- **Free and open source** (GPL-3.0). No watermark, no paywall.

![Qassa's editor with the Ask Qassa chat open](docs/images/ask-qassa.png)

> **Status: early test version (0.1).** Qassa works and has many features, but it has not yet been tested widely on real computers. Expect rough edges, and please [tell us what breaks](#feedback). Linux test builds are available now; Windows and macOS are coming.

---

## What Qassa can do

### One click to "ready to post"
**Make it ready** (in Ask Qassa) takes a talking video and removes the pauses, repeated takes and filler words, adds captions, makes it vertical, adds a zoom, music and a hook title. One **Undo all** takes it all back. → [Ask Qassa](docs/tutorials/ask-qassa.md)

### Captions
Qassa listens to your video and writes every word, in Arabic or English. Pick a look (Pop, Box or Classic), a place and a size. Click a line to fix a word. → [Captions tutorial](docs/tutorials/captions.md)

### Edit the video by editing the words
Open **Text** and your video becomes a document. Select words, press Delete, and that part is cut from the video. **Remove pauses**, **Remove filler words** ("um", "uh", "آآ", "امم") and **Remove bad takes** each work in one click, and red marks show what will be cut before you press. → [Edit by text](docs/tutorials/edit-by-text.md)

### Shorts from a long video
**Shorts** finds the moments in a long video that work on their own (20 to 60 seconds), with a title and an opening hook for each. **Make this short** turns one into a new vertical video. → [Find shorts](docs/tutorials/shorts.md)

### Vertical that follows your face
**Vertical** makes the video 9:16 for phones and keeps the speaker's face in frame, panning when they move. → [Go vertical](docs/tutorials/vertical.md)

### Ask Qassa
Type what you want in your own words ("remove the pauses, make it vertical and add Arabic captions") and Qassa does it, step by step, with one undo for the whole request. → [Ask Qassa](docs/tutorials/ask-qassa.md)

### And more
- **Background**: blur, replace with a colour, or put a picture behind you. → [Background](docs/tutorials/background.md)
- **Music**: original music written for your video's exact length, free of copyright claims, quieter while you talk. → [Music](docs/tutorials/music.md)
- **Your brand**: your logo, name and colour on every new video. → [Brand kit](docs/tutorials/brand-kit.md)
- **Titles and stickers**, **Look** (colour presets and Auto fix), **Motion** (zooms and pans), **Speed**, **Transitions**, **Crop**, **Voice-over**, **Freeze frame**, **Clean up voice**, templates and more. → [More tools](docs/tutorials/more-tools.md)
- **Export** to an MP4 ready to post, without a single settings screen. → [Export](docs/tutorials/export.md)

| | |
|---|---|
| ![Captions on a video](docs/images/captions-pop.png) | ![Shorts found in a long video](docs/images/shorts-found.png) |
| ![Vertical video that follows the face](docs/images/vertical.png) | ![Background blur](docs/images/background.png) |

*These screenshots come from the automated tests and use test clips. Real screenshots will replace them.*

---

## Install

| System | Status | How |
|---|---|---|
| **Linux** (Ubuntu, Kubuntu, Fedora, Arch, CachyOS…) | Test builds | AppImage, Flatpak or .deb. See [Install on Linux](docs/INSTALL.md#linux) |
| **Windows 10/11** | Coming soon | [Windows notes](docs/INSTALL.md#windows) |
| **macOS** (Apple Silicon) | Coming soon | [macOS notes](docs/INSTALL.md#macos) |

**What your computer needs:** a 64-bit computer from about 2013 or newer, 8 GB of memory (16 GB for the best AI models), and about 4 GB of free disk space if you use every AI feature. A graphics card makes captions and Shorts much faster but is not required. See [system requirements](docs/INSTALL.md#what-your-computer-needs).

## Learn Qassa

- [Getting started](docs/getting-started.md): your first video in five minutes
- [Tutorials](docs/README.md#tutorials): one short guide per task
- [FAQ](docs/faq.md): privacy, AI, costs, languages
- [Troubleshooting](docs/troubleshooting.md): blank window, slow AI, downloads, sound
- [Keyboard shortcuts](docs/shortcuts.md)
- **بالعربية:** [دليل البدء](docs/ar/getting-started.md) · [الأسئلة الشائعة](docs/ar/faq.md) · [كل الأدلة](docs/ar/README.md)

## Privacy in one paragraph

Your videos never leave your computer. Captions, Shorts, background removal and everything else run on your machine. Qassa downloads its AI models once (from Hugging Face and GitHub) and then works offline. Qassa has no servers, no account and no tracking. The only exception is if **you** choose to add your own AI service (like OpenAI or OpenRouter) for Shorts and Ask Qassa: then only the words of the video, never sound or picture, are sent to that service. [More in the FAQ](docs/faq.md#privacy).

## Feedback

Qassa is a hobby project in early testing. If something breaks or confuses you, that is useful. Please open an issue with what you did, what you expected and what happened. If you can, start Qassa from a terminal and paste what it prints. See [Reporting a problem](docs/troubleshooting.md#reporting-a-problem).

## For developers

Qassa is a Rust engine with a React + TypeScript interface in a Tauri 2 desktop app. All AI uses open models (whisper.cpp, llama.cpp with Qwen3, Robust Video Matting, RNNoise, SeetaFace).

- [CONTRIBUTING.md](CONTRIBUTING.md): how to build, test and send changes
- [docs/development.md](docs/development.md): build from source
- [docs/how-it-works.md](docs/how-it-works.md): how each feature works inside
- [docs/UX.md](docs/UX.md): the design rules every screen follows
- [CHANGELOG.md](CHANGELOG.md)

## Licence

Qassa is free software under the **GNU General Public License v3.0 or later**. See [LICENSE](LICENSE). An additional permission lets it go on app stores such as the App Store; see [LICENSE-APPSTORE.md](LICENSE-APPSTORE.md).

Bundled third-party pieces:
- Cairo font (captions), SIL Open Font License 1.1
- Twemoji stickers, CC-BY 4.0, by Twitter, Inc and contributors
- Tabler Icons (a curated set of moving line icons), MIT, by Paweł Kuna; licence in `crates/qassa-engine/assets/icons/LICENSE`
- SeetaFace face model (via rustface), BSD-2-Clause
- RNNoise model (via nnnoiseless), BSD-3-Clause

AI models downloaded on first use: Whisper (MIT), Qwen3 (Apache-2.0), Robust Video Matting (GPL-3.0).
