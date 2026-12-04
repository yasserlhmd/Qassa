# Install Qassa

Qassa is in early testing. Right now there are **test builds for Linux**. Windows and macOS builds are being prepared.

- [What your computer needs](#what-your-computer-needs)
- [Linux](#linux): [AppImage](#appimage-easiest-works-everywhere) · [Flatpak](#flatpak) · [.deb](#deb-ubuntu--kubuntu-2404)
- [Windows](#windows) (coming soon)
- [macOS](#macos) (coming soon)
- [After installing](#after-installing)
- [Update and uninstall](#update-and-uninstall)

> **Where to download:** test builds for Linux, Windows and macOS are made automatically on every change at [github.com/yasserlhmd/Qassa](https://github.com/yasserlhmd/Qassa/actions) (open the latest green run, then **Artifacts**). Finished versions will be on the [Releases](https://github.com/yasserlhmd/Qassa/releases) page.

---

## What your computer needs

| | Minimum | Better |
|---|---|---|
| Computer | 64-bit Intel or AMD processor from about 2013 or newer (AVX2) | A recent processor with 6+ cores |
| Memory (RAM) | 8 GB | 16 GB or more |
| Disk space | 500 MB for the app | about 4 GB more if you use every AI feature |
| Graphics card | Not needed | NVIDIA, AMD or Intel with Vulkan drivers: captions and Shorts run several times faster |
| Internet | Only the first time you use each AI feature, to download its model | |

The AI models download **once**, the first time you use each feature:

| Feature | Model | Size |
|---|---|---|
| Captions, Text, Remove pauses/fillers | Whisper large-v3-turbo (or the lighter Whisper small) | about 550 MB (lighter: 190 MB) |
| Shorts with AI, harder Ask Qassa requests | Qwen3-4B (or the lighter Qwen3-1.7B) | about 2.5 GB (lighter: 1.1 GB) |
| Background | Robust Video Matting | 15 MB |

On computers with less than about 12 GB of memory, Qassa picks the lighter models for you. You can change this in **AI models** on the home screen.

> ⚠️ **Not yet verified:** these requirements are estimates from the cloud test machine. They will be updated after testing on real computers.

---

## Linux

Three ways to install. If you're not sure, use the **AppImage**.

| | Works on | Install needed? | Notes |
|---|---|---|---|
| **AppImage** | Any modern distro | No, just run it | Includes everything except graphics drivers |
| **Flatpak** | Any distro with Flatpak | Yes | Sandboxed; best for app stores like Discover. ⚠️ The current test Flatpak is older and has no captions yet |
| **.deb** | Ubuntu / Kubuntu 24.04 only | Yes | Uses the system's FFmpeg 6.1 |

### AppImage (easiest, works everywhere)

1. Download `Qassa_0.1.0_amd64.AppImage`.
2. Make it runnable:
   - **In the file manager (Dolphin, Files, Nautilus):** right-click the file → **Properties** → **Permissions** → tick **"Allow executing file as program"** (Dolphin: "Is executable").
   - **Or in a terminal:**
     ```sh
     chmod +x Qassa_0.1.0_amd64.AppImage
     ```
3. Double-click it, or run `./Qassa_0.1.0_amd64.AppImage`.

If nothing happens or it says **FUSE is missing**, install FUSE 2:

| Distro | Command |
|---|---|
| Ubuntu / Kubuntu 24.04+ | `sudo apt install libfuse2t64` |
| Ubuntu 22.04 | `sudo apt install libfuse2` |
| Arch / CachyOS / Manjaro | `sudo pacman -S fuse2` |
| Fedora | `sudo dnf install fuse fuse-libs` |

Tip: to get Qassa in your app menu, tools like **Gear Lever** or **AppImageLauncher** can add it for you.

### Flatpak

1. Make sure Flatpak is set up (one time):
   - **Kubuntu / Ubuntu:**
     ```sh
     sudo apt install flatpak plasma-discover-backend-flatpak
     flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
     ```
     Then log out and back in.
   - **CachyOS / Arch:** `sudo pacman -S --needed flatpak` (Flathub is added for you).
   - **Fedora:** Flatpak is already set up.
2. Download `qassa-0.1.0.flatpak`.
3. Double-click it (Discover or GNOME Software opens), or run:
   ```sh
   flatpak install --user ./qassa-0.1.0.flatpak
   ```
   The first time, Flatpak downloads the GNOME runtime Qassa needs (about 1 GB, once).
4. Start Qassa from the app menu, or run `flatpak run org.qassa.editor`.

> ⚠️ The current test Flatpak was built before captions were added. Use the AppImage for now to try everything. A new Flatpak will come from the GitHub build.

### .deb (Ubuntu / Kubuntu 24.04)

```sh
sudo apt install ./Qassa_0.1.0_amd64.deb
```

Then start **Qassa** from the app menu. This package only works on Ubuntu-family 24.04 because it uses that system's FFmpeg.

### Graphics card on Linux (optional, recommended)

The Linux test builds can run captions and Shorts on your graphics card through **Vulkan**. You only need working Vulkan drivers:

| Card | What to install |
|---|---|
| **NVIDIA** | The proprietary NVIDIA driver (it includes Vulkan). On CachyOS it is installed by default. |
| **AMD** | Ubuntu/Kubuntu: `sudo apt install mesa-vulkan-drivers` · Arch/CachyOS: `sudo pacman -S vulkan-radeon` |
| **Intel** | Ubuntu/Kubuntu: `sudo apt install mesa-vulkan-drivers` · Arch/CachyOS: `sudo pacman -S vulkan-intel` |

To check: run `vulkaninfo --summary` (package `vulkan-tools`). If it lists your card, Qassa can use it. When Shorts runs, Qassa tells you whether it is "Running on your graphics card" or "on the processor". If the card can't be used, Qassa quietly uses the processor instead.

---

## Windows

> 🚧 **Coming soon.** A Windows build is set up but has not been tested yet.

When it is ready:

1. Download `Qassa_0.1.0_x64-setup.exe` from the Releases page.
2. Run it. Windows may say **"Windows protected your PC"** because test builds are not signed. Click **More info** → **Run anyway**.
3. Start Qassa from the Start menu.

<!-- TODO: confirm installer name, WebView2 requirement, GPU support on Windows, and SmartScreen wording after the first tested build. -->

---

## macOS

> 🚧 **Coming soon (experimental).** Planned for Apple Silicon Macs (M1 and newer).

When it is ready:

1. Download `Qassa-macos-arm64.dmg` and open it.
2. Drag **Qassa** into **Applications**.
3. The test build is not signed by Apple, so the first time: right-click Qassa → **Open** → **Open**. If macOS still refuses, go to **System Settings → Privacy & Security** and click **Open Anyway**.

<!-- TODO: confirm file name, Intel Mac support and GPU (Metal) support after the first tested build. -->

---

## After installing

1. Open Qassa. You'll see **My videos**.
2. Click **العربية** (or **English**) at the top right to switch the language any time.
3. Follow [Getting started](getting-started.md) to make your first video.

Where Qassa keeps things (Linux):

| What | Where |
|---|---|
| Your projects | `~/Videos/Qassa/` (one `.qassa` file per video, saved automatically) |
| Exported videos | `~/Videos/Qassa/Exports/` |
| AI models, music, recordings | `~/.local/share/org.qassa.editor/` |
| Brand kit and AI settings | `~/.config/org.qassa.editor/` |
| Cache (cleaned voice, background masks) | `~/.cache/org.qassa.editor/` |

With Flatpak, the last three are inside `~/.var/app/org.qassa.editor/`.

> ⚠️ Folder paths come from the code (Tauri's standard folders) and have not been checked on every distro yet.

## Update and uninstall

| | Update | Uninstall |
|---|---|---|
| AppImage | Download the new file and delete the old one | Delete the file |
| Flatpak | Install the new `.flatpak` the same way | `flatpak uninstall org.qassa.editor` |
| .deb | `sudo apt install ./` the new `.deb` | `sudo apt remove qassa` |

Uninstalling keeps your videos in `~/Videos/Qassa/`. To also free the space used by AI models, delete them first in **AI models** on the home screen, or remove `~/.local/share/org.qassa.editor/`.

Something not working? See [Troubleshooting](troubleshooting.md).
