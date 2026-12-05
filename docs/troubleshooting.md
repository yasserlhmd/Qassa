# Troubleshooting

Find your problem below. If it's not here, see [Reporting a problem](#reporting-a-problem).

- [Qassa won't start or the window is blank](#qassa-wont-start-or-the-window-is-blank)
- [Captions or Shorts are very slow](#captions-or-shorts-are-very-slow)
- [Graphics card problems (QASSA_NO_GPU)](#graphics-card-problems-qassa_no_gpu)
- [A model download fails or gets stuck](#a-model-download-fails-or-gets-stuck)
- [Your own AI service doesn't work](#your-own-ai-service-doesnt-work)
- [No sound, or the microphone doesn't record](#no-sound-or-the-microphone-doesnt-record)
- [Background removal is slow](#background-removal-is-slow)
- [Export fails](#export-fails)
- [Export is slow](#export-is-slow)
- [Graphics card not used](#graphics-card-not-used)
- [Export switched to safe mode](#export-switched-to-safe-mode)
- [Sound only in one ear](#sound-only-in-one-ear)
- [OBS recording has the wrong sound](#obs-recording-has-the-wrong-sound)
- [A file can't be found](#a-file-cant-be-found)
- [Running out of disk space](#running-out-of-disk-space)
- [Reporting a problem](#reporting-a-problem)

---

## Qassa won't start or the window is blank

**AppImage does nothing / "FUSE" error:** install FUSE 2 (see [Install](INSTALL.md#appimage-easiest-works-everywhere)).

**The window opens but stays white or black** (common with NVIDIA on Wayland). Qassa already sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` for you. If it's still blank, start it from a terminal like this:

```sh
GDK_BACKEND=x11 ./Qassa_0.1.0_amd64.AppImage
```

For Flatpak: `flatpak run --env=GDK_BACKEND=x11 org.qassa.editor`.

If that fixes it, please [report it](#reporting-a-problem) with your graphics card and desktop (KDE/GNOME, Wayland/X11).

**The .deb won't install:** it's only for Ubuntu / Kubuntu 24.04. On other systems, use the AppImage.

## Captions or Shorts are very slow

Writing down the words and finding shorts are the heaviest jobs. Try these, in order:

1. **Use your graphics card.** Check that Vulkan drivers are installed (see [Graphics card on Linux](INSTALL.md#graphics-card-on-linux-optional-recommended)). When Shorts runs, Qassa says whether it's on your graphics card or the processor.
2. **Pick the lighter models** in **AI models** on the home screen: Whisper small for captions, Qwen3-1.7B for Shorts.
3. **For Shorts, use Quick picks** (instant), or [your own AI service](faq.md#can-i-use-chatgpt-or-another-ai-service-instead).
4. Close other heavy apps (browsers with many tabs, games) to free memory.

Rough guide on the processor only: captions take about as long as the video itself, or less; Shorts with AI can take several minutes. *(Not yet measured on real home computers.)*

## Graphics card problems (QASSA_NO_GPU)

If Qassa crashes or shows errors while adding captions or finding shorts, your graphics card driver may be the cause. Tell Qassa to use the processor only:

```sh
QASSA_NO_GPU=1 ./Qassa_0.1.0_amd64.AppImage
```

For Flatpak: `flatpak run --env=QASSA_NO_GPU=1 org.qassa.editor`.

If that fixes it, please [report it](#reporting-a-problem) with your graphics card model and driver version (`vulkaninfo --summary` shows both).

## A model download fails or gets stuck

- Check your internet connection and try again. Downloads continue where they stopped (the AI models screen shows "…% downloaded").
- Make sure there's enough free disk space (up to about 3 GB for the Shorts model).
- Some networks (work, school, some countries) block **huggingface.co** or **github.com**. Try another network.
- If a download is refused after finishing, the file didn't match its fingerprint (it was damaged). Delete it in **AI models** and try again.

**Advanced: put a model in place yourself.** Models live in `~/.local/share/org.qassa.editor/models/` (Flatpak: `~/.var/app/org.qassa.editor/data/org.qassa.editor/models/`). You can point Qassa at another folder with `QASSA_MODELS_DIR=/path/to/folder`. *(The exact file names Qassa expects aren't documented yet.)*

## Your own AI service doesn't work

Press **Test** in **AI models → Your own AI service** and read the message.

- **The address** must start with `https://` (or `http://` only for a service on your own computer) and usually ends in `/v1`.
- **The model name** must be written exactly as your service names it.
- **The key**: paste it again; make sure your account has credit if the service is paid.
- **Ollama / LM Studio**: make sure it's running and the model is downloaded in it.

If it still fails, Shorts falls back to the built-in model or Quick picks.

## No sound, or the microphone doesn't record

- Qassa plays through your system's **default** output. Check it in your system's sound settings, then restart Qassa.
- Check the clip isn't muted: select it and open **Volume**.
- **Voice-over:** Qassa uses the default microphone. Check it's selected and not muted in system settings. With Flatpak, the microphone needs permission (check with Flatseal).

## Background removal is slow

Finding the person runs at a few frames per second, once per video file, in the background. You can keep working meanwhile. Long videos take a while. Export waits until it's done. Click **Stop** in the Background popover to cancel.

## Export fails

- Check there's free disk space in your Videos folder.
- If an original file was moved or deleted, put it back (see below).
- Try again after closing other heavy apps.
- Still failing? [Report it](#reporting-a-problem) with the error message Qassa shows.

## Export is slow

- **Plug in your laptop.** On battery it slows down to save power.
- **Check your graphics card driver.** With a good driver, Qassa exports on the graphics card, which is much faster. See [Graphics card not used](#graphics-card-not-used).
- **Close other heavy apps** (browsers with many tabs, games).
- **Pick a smaller size.** 4K has four times as many dots as 1080p and takes much longer. For phones, 1080p is plenty.
- Things that wait for the first time: background removal and Steady are measured once before export. Later exports of the same video are quicker.

More tips: [Make Qassa faster](tutorials/faster.md).

## Graphics card not used

Shorts says it's running on the processor, or everything is slow even though you have a graphics card.

- **NVIDIA on Linux:** you're probably on the free **nouveau** driver. Install NVIDIA's own ("proprietary") driver and restart. On Ubuntu/Kubuntu use **Driver Manager**.
- **AMD on Linux:** install the Mesa Vulkan driver (`sudo apt install mesa-vulkan-drivers`, or `sudo pacman -S vulkan-radeon` on Arch/CachyOS). It works on all RDNA cards (RX 5000 and newer).
- **Intel on Linux:** `sudo apt install mesa-vulkan-drivers`, or `sudo pacman -S vulkan-intel`.
- **Windows:** update the driver from NVIDIA, AMD or Intel's website.
- **Check that Vulkan works:** in a terminal, `vulkaninfo --summary` should list your card.
- **Did you start Qassa with `QASSA_NO_GPU=1`?** That turns the graphics card off on purpose. Start it normally.

Step by step: [Make Qassa faster](tutorials/faster.md#1-use-the-right-graphics-card-driver).

## Export switched to safe mode

Qassa first tries to export on your graphics card, which is fast. If that fails (often an old driver or an unusual card), Qassa **switches to safe mode by itself** and finishes on the processor.

**Your video is fine.** It has the same quality; it just took longer.

To get fast exports back:

1. Update your graphics card driver (see [Graphics card not used](#graphics-card-not-used)).
2. Restart the computer and export again.

If it switches to safe mode every time, please [report it](#reporting-a-problem) with your graphics card model and driver version.

## Sound only in one ear

Some microphones and cameras record the voice on one side only. **Qassa checks this when you add a video**, and if the voice is on one side, it plays it in both ears, in the preview and the export.

If it still sounds wrong, or you want to change it: select the clip, open **Volume**, and pick another choice under **Sound in**. See [Fix the sound](tutorials/sound.md).

## OBS recording has the wrong sound

OBS can save several sound tracks in one file, for example your microphone on one and game sound on another. If you hear the wrong one (or no voice): select the clip, open **Volume**, and pick another track under **Sound track**. Try each one and listen. See [Fix the sound](tutorials/sound.md#obs-recordings-with-more-than-one-sound-track).

## A file can't be found

"Can't find … Was it moved or deleted?" means a video, sound or picture you used is no longer where it was. Qassa doesn't copy your files; it uses them in place. Move the file back to its old folder (or restore it from the bin), then reopen the video.

## Running out of disk space

- AI models are the biggest: delete ones you don't use in **AI models** (they come back when needed).
- Clean voice copies and background masks are in `~/.cache/org.qassa.editor/`. It's safe to delete that folder while Qassa is closed; Qassa remakes what it needs.
- Old exports are in `~/Videos/Qassa/Exports/`.

---

## Reporting a problem

Thank you, every report helps. Please include:

1. **What you did**, step by step.
2. **What you expected** and **what happened** instead.
3. Your **system** (e.g. Kubuntu 24.04, CachyOS), **desktop** (KDE/GNOME, Wayland/X11) and **graphics card**.
4. **The text Qassa prints in a terminal.** Start it from a terminal, repeat the problem, and copy everything it printed:
   ```sh
   ./Qassa_0.1.0_amd64.AppImage
   # or
   flatpak run org.qassa.editor
   ```
5. A screenshot, if it helps.

Send it as an issue at [github.com/yasserlhmd/Qassa/issues](https://github.com/yasserlhmd/Qassa/issues), or to whoever shared Qassa with you.
