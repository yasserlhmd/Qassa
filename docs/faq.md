# Frequently asked questions

- [General](#general) · [Privacy](#privacy) · [AI](#ai) · [Languages](#languages) · [Videos and files](#videos-and-files)

---

## General

### Is Qassa really free?
Yes. Qassa is free and open source under the GPL-3.0 licence. No subscription, no watermark, no account, no ads, no features behind a paywall.

### Who is Qassa for?
Content creators who want good-looking videos for Reels, TikTok, Shorts and YouTube without learning a professional editor. If you've used CapCut or InShot on your phone, Qassa will feel familiar.

### Do I need an internet connection?
Only the first time you use each AI feature, to download its model. After that, Qassa works fully offline.

### Which computers does it run on?
Linux now (test builds). Windows and macOS are coming. See [Install](INSTALL.md).

### Is it finished?
No. Qassa is an early test version (0.1). It has many features, but it hasn't been tested much on real computers yet. Please report problems: see [Troubleshooting](troubleshooting.md#reporting-a-problem).

---

## Privacy

### Are my videos uploaded anywhere?
**No.** Your videos, sound and pictures never leave your computer. Captions, Shorts, background removal, voice clean-up and everything else run on your machine.

### What does Qassa connect to the internet for?
Only to **download AI models**, once each, the first time you use a feature:
- Listening model (captions): from Hugging Face
- Shorts model: from Hugging Face
- Background helper: from GitHub

Each download is checked against a known fingerprint so a damaged or changed file is refused. Qassa has no servers, no account, no analytics and no tracking.

### What about "your own AI service"?
That's optional and off unless you set it up. If you add one (like OpenAI or OpenRouter) for Shorts and Ask Qassa, Qassa sends **only the text**: the words of the video for Shorts, or what you typed for Ask Qassa. Never sound or picture. Your key is kept in your system's keychain, not in a plain file. If you use Ollama or LM Studio on your own computer, nothing leaves it at all.

### Where are my projects stored?
In your **Videos** folder → **Qassa** (on Linux `~/Videos/Qassa/`), one `.qassa` file per video. Exports go in `Videos/Qassa/Exports/`. See [where Qassa keeps things](INSTALL.md#after-installing).

On an Android phone, each finished video is also put in **Movies → Qassa**, where your gallery and the Files app show it and where it stays if you uninstall Qassa. Videos you are still editing are kept inside Qassa, so uninstalling Qassa deletes them. On an iPhone or iPad, everything is in the Files app under **On My iPhone → Qassa**.

---

## AI

### Which features use AI?
Only these run an AI model:
- **Captions / writing down the words**: Whisper
- **Shorts with AI** and harder **Ask Qassa** requests: Qwen3
- **Background**: Robust Video Matting

Removing pauses and filler words, Remove bad takes, Quick picks, the Story outline, auto zooms, Auto fix colours and the music are **simple rules**, not AI. Qassa labels them honestly.

### How big are the downloads?

| Job | Best | Lighter |
|---|---|---|
| Captions and editing by text | about 550 MB | 190 MB |
| Shorts and hooks | about 2.5 GB | 1.1 GB |
| Background | 15 MB | (only one) |

### What's the AI models screen?
**AI models** on the home screen shows what each AI job uses, what's downloaded and how much space it takes. You can switch between **Best** and **Lighter**, and **Delete** a model to free space (it downloads again next time it's needed). On computers with less than about 12 GB of memory, the lighter models are picked for you.

![AI models](images/ai-models.png)

### Does Qassa use my graphics card?
The Linux test builds use your graphics card for captions and Shorts if it has working **Vulkan** drivers (NVIDIA, AMD or Intel). That's much faster. If it can't, Qassa quietly uses the processor. See [Graphics card on Linux](INSTALL.md#graphics-card-on-linux-optional-recommended).

### Can I use ChatGPT or another AI service instead?
Yes, for **Shorts** and **Ask Qassa**. This helps if your computer is too slow for the built-in model.

1. On the home screen, open **AI models**.
2. Under **Your own AI service**, click **Set up**.
3. Pick your service: **OpenRouter**, **OpenAI**, **Gemini**, **Groq**, **DeepSeek**, **Ollama** or **LM Studio**. Qassa fills in the **Address** for you and shows where to get a key ("Get a key at…"). For another service, type its OpenAI-compatible address yourself.
4. Fill in:
   - **Model name**: as your service names it (for example `deepseek-chat`, or `qwen3:8b` in Ollama).
   - **Key**: paste your key (not needed for Ollama or LM Studio on this computer).
5. Click **Test**. If it says **It works.**, click **Save and use**.

Any service that speaks the "OpenAI chat" format works: OpenAI, OpenRouter, Google Gemini, Groq, DeepSeek, Ollama, LM Studio and more. Using a paid service may cost you money on that service's account. **Forget this service** removes it and its key.

Captions and background removal always stay on your computer.

> ⚠️ **Not yet verified:** the built-in service list has not been tested with real keys for every service yet.

---

## Languages

### Which languages can Qassa caption?
The app offers **Arabic**, **English** and **Detect**. Whisper understands many more languages, and Detect may work for them, but only Arabic and English are tested and supported for now.

### Does Arabic work properly?
Arabic is a first-class language in Qassa: the whole app switches to right-to-left, captions use the Cairo font, and Ask Qassa understands Arabic requests. The timeline still runs left to right, as in every video editor, so playback stays intuitive.

> ⚠️ **Not yet verified:** caption accuracy for different Arabic dialects. Please tell us how it works for yours.

### How do I switch the app language?
Click **العربية** / **English** at the top right of the home screen.

---

## Videos and files

### Which files can I add?
Videos (MP4, MOV, MKV, WebM, AVI, M4V), sound (MP3, WAV, M4A, AAC, OGG, Opus, FLAC) and pictures (PNG, JPG, WebP, GIF).

### Does Qassa change my original files?
No. Qassa never changes your original files. Your edits are a list of instructions kept in the project.

### What happens if I move or delete an original file?
The project needs the original files to play and export. If one is missing, Qassa tells you which ("Can't find … Was it moved or deleted?"). Put it back where it was.

### Do I need to save?
No. Qassa saves all the time. "All changes saved" at the top tells you it's done.

### What does export make?
An MP4 at 1080p (tall, wide or square, from your video's shape), 30 frames per second, ready for every social app. See [Export](tutorials/export.md).

### Can I use music from the Music button on YouTube or Instagram?
Yes. It's written fresh for your video by Qassa on your computer, so there's no copyright owner to claim it.
