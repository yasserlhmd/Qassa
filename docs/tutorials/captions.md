# Add captions

Most people watch videos with the sound off. Captions put the spoken words on screen so they can follow anyway. Qassa writes them for you, in Arabic or English, on your own computer.

![The Captions panel](../images/captions-panel.png)

## Steps

1. Open your video and click **Captions** in the bottom bar.
2. Under **Spoken language**, pick **العربية**, **English** or **Detect**.
3. Click **Add captions**.
   - The first time, Qassa downloads its listening model (about 550 MB, or 190 MB for the lighter one). You'll see "Getting the listening model… %". After that it works offline.
   - Then you'll see "Listening… %". This takes from a few seconds to a few minutes, depending on the video's length and your computer.
4. The captions appear on the preview. Choose how they look:
   - **Look:** **Pop** (big words, the spoken word lights up in your colour), **Box** (calm, on a box) or **Classic** (yellow).
   - **Where:** **Top**, **Middle** or **Bottom**.
   - **Size:** **S**, **M** or **L**.
5. Play the video to check them.

## Fix a wrong word

The panel lists every line. **Click a line to fix its words**, type the correction and press Enter. Fix names and special words this way.

## Already have subtitles?

If you have an SRT or VTT file for your video (from a translator, YouTube or another app), open **Captions** and click **Use an SRT or VTT file**. The words appear as captions right away, with no listening. The times in the file should match your recording. Once you have captions, the same button replaces them with a file. Undo brings the old ones back.

## Subtitles viewers can turn on

When you export with **Captions file (SRT)** picked, Qassa saves an .srt next to the video and also puts the captions inside the video as a subtitle track. Players such as VLC and YouTube let viewers turn it on or off.

## Hide or remove captions

- Untick **Show on video** to hide them but keep the words (useful if you only want to [edit by text](edit-by-text.md)).
- **Remove captions** takes them off. Undo brings them back.

## Tips

- If you already clicked **Write down the words** in Text, your captions are already there. Just open Captions to style them.
- Captions follow your edits: when you cut a part, its words go too.
- Your [brand colour](brand-kit.md) is used for the highlighted word in Pop and Box.
- Captions are drawn with the Cairo font, so Arabic looks the same on every computer and in the export.
- Captions are burned into the exported video. *(A separate subtitle file, like .srt, is not available yet.)*

## Good to know

- A slow computer? In **AI models** (home screen), choose the **Lighter** listening model. It's about 3 times faster but makes more mistakes, most of all in Arabic.
- With a graphics card and working Vulkan drivers, listening is much faster. See [Install](../INSTALL.md#graphics-card-on-linux-optional-recommended).

> ⚠️ **Not yet verified:** accuracy on real Arabic dialects (Gulf, Egyptian, Levantine…) and on noisy recordings. Please report how well it works for you.
