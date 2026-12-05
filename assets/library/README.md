# Qassa library: starter content (v1.6)

This folder is the starter content for the v1.6 asset library described in the design doc "Qassa asset library and Copy a style". Everything here was made for Qassa: drawn as SVG, written as JSON or synthesised from maths. Nothing was copied from a film, a show, a platform or another app.

This is content only. The engine and the interface are not wired to it yet. The build work (the `qassa-library` crate, the Overlay and Card model, the Library panel) reads `manifest.json`.

## What's here

| Folder | Kind | Count | What |
|---|---|---|---|
| `shapes/` | `shape` | 21 | Rounded box, pill, circles (one hand-drawn), underline, highlighter, three arrows, speech, thought and shout bubbles, check, cross, sparkle, heart, focus corners, spotlight, progress bar |
| `text-holders/` | `text-holder` | 13 | Three lower thirds, quote card, number badges, 1-2-3 list, "Did you know?", question card, chapter title, Arabic star frame, counter, label tag |
| `cards/` | `card` | 11 | Full-frame time and meme cards: "1000 years later" in sunny cartoon and documentary looks, Meanwhile and Back to the story on a film slate, The next day on a typewriter, Plot twist and Day N on VHS, To be continued on chalk, Ad break, Expectation vs reality, Before and after |
| `ctas/` | `cta` | 9 | Follow, Subscribe, Like, Link in bio, Comment, Save, Share, Shop now, Swipe up. Our own icons, no platform logos |
| `intros/` | `intro` | 4 | JSON templates: name and handle, logo reveal, glitch title, minimal title |
| `outros/` | `outro` | 3 | JSON templates: follow card, subscribe and watch next, thanks |
| `transitions/` | `transition` | 9 | Parameters for engine effects on the creator's own footage: zoom punch, whip pan, glitch, flash, spin, shake, ink wipe, page turn, freeze frame with record scratch |
| `stickers/` | `sticker` | 6 | A first Gulf set: crescent, palm, finjan, dallah, lantern, wow burst |
| `sounds/` | `sound` | 48 | Sound effects synthesised by `sounds/make-sounds.sh`, mono Opus in Ogg, all under 3 s |
| `fonts/fonts.json` | `font` | 13 | 10 Arabic and Latin fonts plus 3 Latin-only fonts, all SIL OFL 1.1. Listed for the build to fetch; no font files are stored here |

The whole folder is under 1 MB.

## manifest.json

`manifest.json` has one entry per item. The fields follow the design doc's item manifest:

- `id`: unique, prefixed by kind (`shape-pill`, `card-plot-twist-vhs`, `sound-whoosh-soft`).
- `kind`: `shape`, `text-holder`, `card`, `cta`, `intro`, `outro`, `transition`, `sticker`, `sound` or `font`.
- `name` and `tags`: `{en, ar}`. Tags are for search in both languages.
- `file`: path relative to this folder. For fonts it points into `fonts/fonts.json` (`fonts/fonts.json#amiri`).
- `licence` (SPDX id), `author`, `source`, `attribution` (null when no credit is needed), `pack` (`core` ships in the installer, `fonts` downloads on first use).
- `fields`, on text holders, cards, CTAs, intros and outros: each editable text with `id`, `label {en, ar}`, `default {en, ar}`, `maxChars`, `maxLines`, a `box` in SVG units, `align`, `size` and a `font` per language.
- Other keys where they apply: `size` (the SVG's width and height), `sound` (the matching sound id), `durationSec`, `mirrorForRtl`, `drawOn`, `theme: "fixed"`, `fit` and `safeArea` (cards), `pattern` (cards with a number in them), `alternatives`, `params`, `uses` (the items a template uses).

`counts` at the top gives the number of items of each kind. `theming` repeats the rules below.

## How the SVGs are themed

- **Accent colour.** Each themeable SVG paints its accent with `currentColor`, and its root `<svg>` has `color="#ff7a45"`, which is `DEFAULT_ACCENT` in `crates/qassa-timeline/src/graphics.rs`. To use the brand accent, replace that root `color` attribute before rendering; resvg resolves `currentColor` from it. Stickers and the spotlight have `"theme": "fixed"` and keep their own colours.
- **Text fields.** Each editable text is a `<text id="field-<id>" data-field="<id>">` holding the English default, so a file previews correctly as it is. The engine puts the user's words into every element with that `data-field` (the VHS cards use three copies for the colour fringe). It then wraps and shrinks the words to fit the field's `box` and sets `direction="rtl"` for Arabic. SVG text does not wrap by itself. Fonts fall back to Cairo, which the engine already bundles.
- **Right to left.** `mirrorForRtl: true` means the graphic, not the text, is flipped left to right in Arabic videos, and start-aligned text moves to the right edge of its box. This covers the lower thirds, list, tag, arrows and CTAs.
- **Cards** are 1920 x 1920 with `fit: "cover"`. Everything that matters sits in the centre 1080 x 1080 (`safeArea`), so a card works on 9:16, 1:1 and 16:9 without a separate layout.
- **Counting words in Arabic.** The "N later" cards carry a `pattern` with units and Arabic number forms: 1 and 2 use the singular and dual words with no digit (بعد سنة، بعد سنتين), 3 to 10 use the plural (بعد ٣ سنوات), and 11 and up use the singular (بعد ١٠٠ سنة). The default is بعد ألف سنة.

## Intros, outros and transitions (JSON)

Templates (`qassa.library.template/1`) list `fields`, a `background` (the video, a colour or `accent`) and `layers`. Each layer is one of:

- `ref`: a library item.
- `text`: a field.
- `image: "brand.logo"`.

Each layer has a position, a size and keyframes. `x` and `y` are the layer's centre as a share of the frame. `size` is its width as a share of the frame's short side. Keyframe times are in seconds. `sounds` places library sounds in time. Fields with `from: "brand.handle"` are filled from the brand kit.

Transitions (`qassa.library.transition/1`) name an engine effect with its default length, parameters and sound. They hold no media.

## Sounds

`sounds/make-sounds.sh` regenerates every `.ogg` from FFmpeg's `aevalsrc` source. It uses sine waves, pitch sweeps and noise through a small state-variable filter written in the expression, with no recordings. Each sound is measured on a looped copy and brought to about -16 LUFS. Its true peak is never allowed above -1 dBTP, so the shortest hits (click, tick, typing) end up quieter, around -20 to -26 LUFS, which suits them. The script checked every file with ffprobe: all are under 2.6 s, mono, 48 kHz Opus at 64 kbit/s, with peaks at or below -1.1 dBFS.

```sh
assets/library/sounds/make-sounds.sh            # all of them
assets/library/sounds/make-sounds.sh pop ding   # just these
```

Nobody has listened to these sounds. They were checked only by measurement, so give them a listening pass before release and tune the formulas in the script if needed.

## Fonts

`fonts/fonts.json` lists Cairo, Tajawal, IBM Plex Sans Arabic, Noto Kufi Arabic, Noto Naskh Arabic, Amiri, Reem Kufi, Almarai, Readex Pro and Lalezar (Arabic and Latin), plus Inter, Bebas Neue and Anton (Latin only). Each entry gives the upstream repository and the `google/fonts` directory. The pack build fetches the files, pins their SHA-256 like the model downloads do, and ships each font's `OFL.txt` beside it. Cairo ExtraBold is already in `crates/qassa-engine/assets/fonts/`.

## Hard rules for this library

1. **Original or openly licensed only.** Items made for Qassa are released as CC0-1.0. Anything from outside must be on the allow-list (CC0-1.0, CC-BY-4.0, CC-BY-SA-4.0, OFL-1.1, Apache-2.0, MIT, GPL-3.0-or-later), with its credit in `attribution`. See [LICENSES.md](LICENSES.md).
2. **No film or TV clips, stills or audio**, English or Arabic, and no imitation of a show's own title card or font. The meme cards recreate the beat ("1000 years later", "Meanwhile…", "Plot twist") in our own looks.
3. **No platform logos or trademarks.** CTAs use generic icons (bell, heart, bookmark, link, bag) and plain words. Nothing may look like a platform's logo or button.
4. **No downloads from YouTube, TikTok, Instagram or X**, by hand or with a tool such as yt-dlp, for this library or anything else in Qassa.
5. **No GIPHY or Tenor media.** Their terms do not allow storing their GIFs.
6. **Keep the core pack small.** Prefer SVG, JSON and generated sound. Large or optional sets go in download packs with pinned hashes.
