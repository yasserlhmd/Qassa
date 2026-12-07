# Will Qassa run on my device?

Short answer: **yes, on most computers from the last ten years.** Editing, captions and export work on all of them. What changes is **speed**, and whether the heaviest AI jobs run on your computer or need a little help.

This page sorts computers into five groups, from **Basic** to **Workstation**, and shows what each feature does in each one.

## Find your group

| Group | Typical computer |
|---|---|
| **Basic** | An older laptop: 4 processor cores, 8 GB of memory, no separate graphics card |
| **Light** | A thin laptop from the last few years: 4 to 6 cores, 8 to 12 GB of memory, built-in graphics |
| **Standard** | A normal laptop or desktop today: 6 to 8 cores, 16 GB of memory, built-in graphics or a small graphics card. Or a Mac with M1, M2, M3 or M4 and 16 GB |
| **Strong** | A gaming laptop or desktop: 8 or more cores, 16 to 32 GB of memory, a graphics card with 6 to 8 GB of its own memory |
| **Workstation** | A computer for 3D or video work: 12 or more cores, 32 GB of memory or more, a graphics card with 12 GB or more. Or a Mac with an M Pro, Max or Ultra chip |

Not sure which group you're in? Soon Qassa will tell you. See [What this device can do](#what-this-device-can-do) below.

## What each feature does in each group

What the words mean:

- **Fast**: works without much waiting.
- **Slower**: works fully, you just wait longer. You can keep editing while it runs.
- **Lighter version**: Qassa uses a smaller AI model. The result is a little less good, but quick.
- **Not on this device**: too heavy for this computer. You still have a way out (see below the table).

| Feature | Basic | Light | Standard | Strong | Workstation |
|---|---|---|---|---|---|
| Editing and preview (1080p) | Slower | Fast | Fast | Fast | Fast |
| Editing 4K or phone video (HEVC) | Slower* | Slower* | Fast | Fast | Fast |
| Captions, Edit by text, Remove pauses | Lighter version | Lighter version | Fast | Fast | Fast |
| Shorts with AI, harder Ask Qassa requests | Not on this device | Lighter version | Slower | Fast | Fast |
| Translate captions | Not on this device | Lighter version | Slower | Fast | Fast |
| Background (blur or replace, no green screen) | Slower | Slower | Slower | Fast | Fast |
| Green screen | Slower | Fast | Fast | Fast | Fast |
| Steady (take out shake) | Slower | Slower | Fast | Fast | Fast |
| Clean up voice | Slower | Fast | Fast | Fast | Fast |
| Music, Cut to the beat, sound effects, read aloud | Fast | Fast | Fast | Fast | Fast |
| Export 1080p | Slower | Slower | Fast | Fast | Fast |
| Export 4K | Slower | Slower | Slower | Fast | Fast |
| Your presenter (match lips to new words) | Not on this device | Not on this device | Not on this device† | Slower† | Fast† |
| Depth motion for photos (optional download, 99 MB) | Slower | Slower | Fast | Fast | Fast |
| Pictures from words (optional download, 6.7 GB) | Not on this device | Not on this device | Slower‡ | Fast‡ | Fast‡ |
| Short clips from words (optional download, 6.8 GB) | Not on this device | Not on this device | Not on this device | Slower‡ | Slower‡ |
| Music from words (optional download, 3.3 GB) | Coming in an update | Coming in an update | Coming in an update | Coming in an update | Coming in an update |

† Needs an NVIDIA card with 6 GB or more (fast from 8 GB) and the maker's driver, an AMD card with 8 GB or more on Linux (slower, still being tested), or an Apple silicon Mac with 16 GB (slower), plus 12 GB of memory. It is an optional download, shown only when this computer can run it.

‡ "Make new things" on the AI models screen (Settings). Each part is off until you download it, and is shown only when this computer can run it, with one line saying why not ("needs a stronger graphics card"). Pictures from words need 12 GB of memory and a graphics card with 6 GB or more (fast from 8 GB), an Apple silicon Mac with 16 GB, or, slowly (several minutes a picture), a processor with 6 cores and 16 GB of memory. Short clips need 16 GB of memory and a graphics card with 8 GB or more, or a Mac with 24 GB, and are slow everywhere: about 2½ minutes for a two-second clip on a 12 GB card, about 6 minutes on an 8 GB card. On Linux the picture and clip program needs a system from 2024 or later (glibc 2.39, as in Ubuntu 24.04); without the Vulkan graphics library it runs on the processor. Qassa checks this, and that there is room on the disk, before anything downloads. Depth motion runs on the processor on any computer with 4 GB of memory. Music from words is listed, but its program has no published build Qassa can check yet, so it is not offered until an update. Everything made is marked as made with AI, with the model's name and licence, and an export with such things gets a short note beside it (`<video>.ai.txt`).

\* Turn on smooth preview copies and it becomes fast. See [Make Qassa faster](tutorials/faster.md#smooth-preview-copies-for-4k-and-phone-video).

These work on every computer, with no AI download: **Quick picks** for Shorts, and the simple **rules** versions of Ask Qassa and the Post kit.

### The way out when a feature is "Not on this device"

You have two choices:

1. **Use a computer with a graphics card.** Copy your project and its videos to a stronger computer (yours, or one at home or at work) and do that step there.
2. **Use your own AI key.** Shorts, Ask Qassa and translating captions can use an online AI service you pick, such as OpenRouter, OpenAI, Gemini, Groq or DeepSeek. The hard thinking happens on their computers, so even a Basic laptop is fast. Only the words are sent, never your video. See [Can I use ChatGPT or another AI service instead?](faq.md#can-i-use-chatgpt-or-another-ai-service-instead)

Captions, background and voice clean-up always stay on your computer.

> ⚠️ **Not yet verified:** the groups and the table are estimates. They will be checked and updated after testing on real home computers.

## Minimum and recommended

**Minimum** means Qassa runs and every basic feature works. **Recommended** means most features are fast.

### Windows

| | Minimum | Recommended |
|---|---|---|
| System | Windows 10 or 11, 64-bit | Windows 11 |
| Processor | 64-bit Intel or AMD from about 2013 or newer (AVX2) | 6 or more cores |
| Memory | 8 GB | 16 GB or more |
| Graphics | Any | NVIDIA, AMD or Intel graphics with up-to-date drivers |
| Disk space | 500 MB, plus up to 4 GB for AI models | A fast SSD with 20 GB free for videos and exports |

The Windows version is still being prepared. See [Install](INSTALL.md#windows).

### macOS

| | Minimum | Recommended |
|---|---|---|
| Computer | A Mac with Apple silicon (M1 or newer) and 8 GB of memory | Any M chip with 16 GB of memory, or an M Pro or newer |
| Disk space | 500 MB, plus up to 4 GB for AI models | 20 GB free for videos and exports |

The macOS version is still being prepared. Support for older Intel Macs is not confirmed yet. See [Install](INSTALL.md#macos).

### Linux

| | Minimum | Recommended |
|---|---|---|
| System | Any 64-bit Linux that runs AppImage or Flatpak | Kubuntu 24.04, CachyOS or another up-to-date system |
| Processor | 64-bit Intel or AMD from about 2013 or newer (AVX2) | 6 or more cores |
| Memory | 8 GB | 16 GB or more |
| Graphics | Any | NVIDIA (with NVIDIA's own driver), AMD or Intel with Vulkan drivers |
| Disk space | 500 MB, plus up to 4 GB for AI models | A fast SSD with 20 GB free for videos and exports |

To set up your graphics card, see [Graphics card on Linux](INSTALL.md#graphics-card-on-linux-optional-recommended) and [Make Qassa faster](tutorials/faster.md).

> ⚠️ **Not yet verified:** these numbers are estimates. They will be updated after testing on real computers.

### Which graphics path each download uses

Captions and Shorts with AI use the graphics card in every download. **Windows** and **Linux** use **Vulkan**, which works with NVIDIA, AMD and Intel graphics. **Mac** uses **Metal**, built into every Apple silicon Mac. There is also a test build for Linux that uses **CUDA**, for NVIDIA cards only; it is not part of the normal downloads. If your graphics card can't be used, Qassa simply does the work on the processor instead.

## What this device can do

*Coming soon.*

A new screen in **Settings**, called **What this device can do**, will test your computer once and tell you:

- which group it's in: Basic, Light, Standard, Strong or Workstation,
- what each feature will do on it: Fast, Slower, Lighter version or Not on this device,
- and, where something is too heavy, the way out.

The test runs **only on your computer**. Nothing is sent anywhere. It runs once and Qassa remembers the result. You can run it again any time, for example after you update your graphics card driver or move to a new computer.
