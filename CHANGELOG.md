# Changelog

All notable changes to Qassa are listed here, newest first. Qassa follows [Semantic Versioning](https://semver.org/) once it reaches 1.0; until then, test builds are numbered 0.x.

The milestone names (v0.1 to v1.x) below are the steps on the [roadmap](https://claude.ai/artifact/BynqrRUytxSitrYLsvGoAt). The app itself is still version **0.1.0** in all test builds.

## [Unreleased]

### Changed
- **Qassa opens as a chat.** The buttons of the old home screen are gone: one message box asks "What are we making?", in English or Arabic, and works with no key and nothing downloaded. Say an idea and Qassa writes a script you can change and makes the video; drop clips in and say what to do with them. Your videos are in a list at the side, and each one keeps its own conversation. A video opens as a chat beside the picture: ask for a change, see the plan, say "yes", and get choices for what to do next. Type **/** for everything Qassa can do. All the tools are still there under **Edit by hand**, and the other ways to start (teleprompter, no filming, ads, episodes, coming up) are under **+**. On a phone the picture stays on top and the chat is under it.
- **The browser version edits by chat too**, and makes a video from one sentence.
- **Big words**: a new title look, very large in the middle of the picture and sized by how many words there are. Videos made from an idea use it.
- **Videos made from one sentence look like videos, not slides.** Each line is its own scene: soft painted light that moves slowly, an icon that draws itself and fits what is said, a gentle fade to the next, and a line that fills as it plays. Pick from six colour looks, put **your own photos** behind the words, or let Qassa find **free photos online** (desktop app; asked for first, credits kept). In the desktop app a voice reads it and the words light up as captions. The finished video starts playing at once.
- **Points for your script, with nothing set up.** For everyday subjects (sleep, money, study, food, travel and about twenty more) Qassa writes the points itself, in English and Arabic, with no AI and no internet. An AI on your computer, or your own key, writes them for any subject. Otherwise it asks once, on three short lines.
- **The browser version says what it can do** on its opening screen, and what needs the desktop app.

### Fixed
- **The browser version no longer freezes the picture after you add clips.** The clip check fetched every picture three times over and held up the preview for up to 20 seconds, and judged clips on the wrong pictures. It now works on its own small copy.
- **Made music is now heard on laptop and phone speakers.** Most of each mood's sound was bass under 200 Hz, which small speakers barely play, and with ducking under a voice it sounded like no music at all. Pieces are now voiced for small speakers (less low end, more middle and top), levelled by loudness, and put under the video a little louder (-6 dB instead of -9 dB). A new test checks every mood is heard under a voice and in the pauses of an exported video.

### Added
- **Seven tools from the big editors**, each by hand and by asking Qassa:
  - **Speed curves** (Speed → More options → Speed curve): slow motion on one moment and normal speed around it, slow landing, speeding up, or bullet time; the curve is drawn, and the sound follows like tape. Ask "slow motion in the middle".
  - **3D moves** (Motion → More options → 3D): the picture turns like a card in depth: flip in, swing in, tilt back or float, plus tip, turn and depth sliders at any moment. Ask "flip it in 3D".
  - **Colour steps** (Look → More options → Colour steps): a chain of small grades, each on the whole picture or only on skin, sky, greens, reds, the dark parts or the bright parts, each one can be turned off. Ask "make the sky bluer".
  - **Particles** (More tools → Effects → Particles): confetti, snow, sparkles, bubbles, rain, hearts, dust or embers from the playhead, with amount and wind; the same in preview and export. Ask "add confetti".
  - **Words that follow a moving thing**: a title or sticker can follow a face, whatever moves most, or a spot you click (Titles → Follow). Ask "make the title follow the moving car".
  - **Grouped clips** (More tools → Effects → Group): clips become one clip you move, trim and colour together, and open back out any time. Ask "group these clips".
  - **Plugins** (More tools → Effects → Plugins): sound and picture effects anyone can write in WebAssembly, run in a sealed box. Echo, Bit crusher, Poster and Old TV come with Qassa. See [docs/plugins.md](docs/plugins.md).
- **Finger gestures that feel right.** Two fingers pinch the timeline to zoom, following the fingers smoothly and zooming around the spot between them; sliding both fingers scrolls. A trackpad's pinch and Ctrl + wheel zoom in small steps instead of jumping 20 % at a time, around the pointer. One finger swipes the timeline without moving the playhead; a tap seeks; a double tap fits the whole video. A tap picks a clip, hold then slide moves it, and the trim handles (wider on phones, no longer covered by the transition diamond) trim at once. Two fingers zoom into the preview to check details, one finger moves around, a double tap or **Whole picture** goes back. The page itself never zooms. Checked by new tests with real multi-finger touches in Chromium.
- **Pro tools, kept out of the way.** A check against Premiere, DaVinci Resolve, Final Cut, CapCut, Kdenlive and After Effects found the manual tools pros reach for that Qassa lacked; they are now in, each behind More options so beginners never see them:
  - **Pro colour** (Look → More options → Pro colour): tint, shadows and highlights; **use a .cube colour grade** from Resolve, Premiere, Final Cut or a LUT pack, with a strength slider; and **scopes** (histogram and waveform) with a plain-words warning when whites or blacks lose detail.
  - **Blend and mask** (Layout → Blend and mask): eight blend modes (multiply, screen, overlay, add, darken, lighten, difference) and a box or oval mask with a soft edge, inside or outside. The mask moves with the picture.
  - **Turning and easing keyframes** (Motion → by hand): turn the picture at a moment, and pick how it travels to the next moment: smooth, steady or jump.
  - **Sound mix** (Volume → Mix): fade in and out, left/right balance, bass and treble, and volume at the playhead (for dips under a voice).
  - **Play backwards** (Speed), **slip** (Alt + ← →: another part of the clip in the same place) and **roll** (Alt + Shift + ← →: move the cut between two clips).
- **No filming.** A new home card makes a video with no camera: say what you have (an idea or some words, photos, your own audio, or a product) and pick one of three looks made from it. Photos become a story with a slow zoom that keeps faces in view and cuts on the beat of music made for it; words move on screen one word or one line at a time, read by a voice on your computer or matched to your own recording; lists and quotes become numbered cards in your brand colours; audio gets its cover, a moving waveform and its words as captions; lyrics and recitations show line by line with the word heard lit up, marks kept as typed and verse numbers in ١٢٣ or 123. Any of them can be an ad, written and checked by the ad maker's rules (real photos only, the maker's claims marked as theirs, no made-up reviews). Everything lands as ordinary pictures, titles, captions and sounds you can edit. In the editor, **More tools › Scenes, no filming** adds the same scenes to a filmed video at the playhead or over the clip you picked, on top (the sound keeps playing) or instead of that part. Nothing is downloaded and only your own audio is used.
- **No filming: more to start from.** **My screen** records a window or the whole screen (the system's own picker; on Linux the desktop portal, so Wayland works too), with your voice if you like, after a 3-2-1 countdown, and frames it on your colours with a title, or shows it full. **A PDF or slides** turns each page into a scene, whole on your colours or filling the frame with a slow zoom, read aloud page by page (its own words, or your notes); pick pages under More options. PDFs are drawn on your computer by hayro, nothing is uploaded. Both work as a new video, as B-roll in a filmed video, and as an ad.
- **No filming: drawn scenes.** **Numbers** turns a small table (typed, pasted from a spreadsheet or a CSV file) into a chart that draws itself: bars, a line, a ring or one big number counting up, in your brand colours, with Arabic labels right to left and ١٢٣ digits if you like. Bars always start at zero, nothing is in 3D, and **Where are these numbers from?** is written under the chart (an ad can't be made without it). **A drawing on a board** (under More ways) turns your photo or drawing into lines drawn one by one, as if by hand, with a pen, on a white board, a chalkboard or paper, keeping pace with the words read aloud; the picture can come in, in colour, at the end. **Moving icons** (about 200 line icons from Tabler Icons, found by a word in English or Arabic) pop in, draw themselves on, bounce or float, on any scene or as stickers in the editor (Titles › Stickers › Icons). All drawn on your computer; each works as a new video, as B-roll and as an ad.
- **Make new things** (optional, AI models screen; each part off until downloaded, and hidden on computers that can't run it, with the reason). **Pictures from words** (Z-Image-Turbo through stable-diffusion.cpp, Apache-2.0) fill a scene's background in words, lists, B-roll and ads. In an ad Qassa makes only the place or the mood: words that name the product, its brand or a product word are refused, on screen and in the app's own code. **Short clips from words** (Wan 2.1 1.3B, Apache-2.0, strong graphics cards only). **Depth motion** (Depth Anything V2 Small, Apache-2.0, on any computer) moves through a real photo in 3D for photo stories and product ads; a product shot stays the real product, only moved. **Music from words** (ACE-Step 1.5, MIT, no singing) sits next to the built-in music; it is listed but not offered until its program has a build Qassa can check. Each download shows its size and about how long it and each thing take; every file is pinned to a fixed version and checked against its SHA-256. Everything made is marked as made with AI with the model and licence (like a stock credit), the ready-to-post check asks for the AI label, and exports get a `<video>.ai.txt` note beside them (no C2PA: it needs a signing certificate).
- **Free pictures online** (Settings, off until you turn it on): **Find pictures for my words** searches Openverse and Wikimedia Commons (no key), and Pexels and Pixabay with your own key, for pictures behind your words and B-roll. Only free-to-use licences (CC0, CC BY, CC BY-SA, the Pexels and Pixabay licences); each picture keeps its source, author and licence, and the ready-to-post check lists the credits to add and warns about share-alike pictures.
- **Ask Qassa has three modes.** **Plan** (where it starts) lists the smallest steps and changes nothing until you press Do it; untick steps or type more to add to the plan. **Action** does exactly that plan, with a live checklist of what is done, what runs now and what is next, and checks every step afterwards ("Checked: the video is 3 s shorter"). **Debug** investigates a problem you describe ("the music drowns my voice"), shows the most likely cause and fixes it in one click. Helpers for cutting, words, sound, picture and sharing work side by side when nothing they touch overlaps. Works with the built-in AI model and with your own key; Debug's checks always stay on your computer.
- Ask Qassa can **turn the music down under the voice** ("duck the music").
- **Series.** Make a series once (its name, an opening and an ending, each your own clip or a library card, a look, a caption style and the episode count), then start each episode from **New episode** on the home screen. The opening, ending, look and captions are in place, "Episode 4" (or "الحلقة ٤" for an Arabic series) is on screen after the opening, and the number goes up by itself (you can change it). Clips you add get the series' look and go before the ending. Series are kept in Qassa's data folder as `series/series.json`, with copies of the opening and ending files.
- **Look extras**: film grain, dark edges (vignette) and cinema bars (2.39:1) under More options in Look, drawn the same in preview and export. **Save colours as a .cube file** puts the look's colours in a 33-point 3D LUT in the Exports folder for other editors (Resolve, Premiere, Final Cut). A LUT holds colour only: grain, dark edges and bars stay in Qassa.

### Changed
- **Simpler screens.** The editor shows the main tools first; the rest wait under **More tools**. Panels show their essentials, with less common settings under **More options** (captions translate, font, place and size; title motion and length; music beat cut and sound effects; export size, file size, shapes and extras; which ear; style parts and strength; green screen; moving a clip by hand). Brand, AI models, your devices and the device check moved into **Settings** on the home screen.
- **Export to a file size**: pick "Under 10 MB" (Discord and chat apps), "Under 25 MB" (email), 50 MB or 100 MB, and each video is made to fit. Long videos get a slightly smaller picture when that looks cleaner than squeezing.
- **Subtitles you already have**: bring an SRT or VTT file into Captions instead of waiting for Qassa to listen. Old Arabic files saved in Windows encoding read correctly too.
- **Subtitles inside the video**: when you export with the captions file picked, the video also carries them as subtitles viewers can turn on in their player.
- **This computer**: a new screen on the home page says, in plain words, what runs well on your computer and what runs slower, with about how long each takes for a 10-minute video. A one-second speed test and your memory and graphics card place the computer in one of five levels, and Qassa picks the right size of AI model for it (new lightest captions and shorts models for older laptops). You can choose another size, test again or go back to the suggestions. Nothing leaves your computer.
- Captions and Shorts use the graphics card on Windows and Mac too, not only on Linux, so they finish much sooner. If your graphics card can't help, they run on the processor as before.

### Changed
- The app is now called **Qassa** (قصّة, "story"). Your videos, music and settings move over by themselves on first start, and old .sard project files still open.
- Smoother playback: the preview draws at screen size while playing (sharp again on pause), and the timeline no longer redraws every clip as the playhead moves.
- Faster export: pictures are drawn on one thread while the previous ones are encoded on another.
- New look: the Qassa mark, app icon and logo.

### Fixed
- Videos filmed upright on a phone now show upright, not on their side.
- HDR videos from iPhones and other phones show in normal, bright colours instead of dim and washed out.
- HD videos keep their true colours (no more orange-ish reds).
- No more clicks where sound is cut: each cut edge fades over a few milliseconds.
- Even loudness: exports are turned to about -14 LUFS, the level YouTube, TikTok and Instagram play at, with peaks kept under -1 dB so nothing clips.
- Exported videos carry HD colour tags, so phones and browsers show the same colours as the preview, and start playing online before they finish downloading.
- Voice clean-up works through long recordings piece by piece, so an hour-long podcast no longer needs gigabytes of memory.
- Previews, imports, saving and other heavy steps no longer make the window stop responding while they run.
- One failed step can no longer leave the whole app stuck.
- Your AI service key, language and export choices carry over from Sard.
- Tighter security rules for the app window (content security policy).
- Downloads (AI models, voices) also trust the computer's own certificates, so they work behind company networks and antivirus that check HTTPS.

### Added
- **Smooth preview for 4K and phone videos**: big videos and phone HEVC get a light copy made in the background, so the preview plays smoothly; the top bar shows how far it got. Your export always uses the original, full-quality file. The graphics card now also decodes video where it can (NVIDIA, VA-API, Direct3D 11, VideoToolbox), and Qassa quietly switches to software decoding if the card has trouble.
- **Faster export with your graphics card**: Qassa now tries the graphics card's own video encoder first (NVIDIA, Intel Quick Sync, AMD, VA-API on Linux, Apple VideoToolbox, Windows Media Foundation). It checks once with a one-second test, and if the card's encoder isn't there or fails, it uses the safe software encoder as before.
- **Sound in both ears, and OBS sound tracks** (Volume menu): a recording with the microphone on one side only is found when you import it and plays in both ears. Files with more than one sound track, like OBS recordings, let you pick the track to hear; captions, voice clean-up and the waveform follow your pick.
- **Steady** (Crop menu, or ask the chat "stabilize my shaky video" / «ثبّت الفيديو»): takes the shake out of hand-held video and keeps slow pans and walks. Qassa measures the shake once, in the background, and zooms in a little to hide the moved edges. A person moving in the picture is not mistaken for shake.
- **Green screen** (Background menu, or ask the chat "remove the green screen" / «شيل الشاشة الخضراء»): pick green or blue and the screen behind you disappears, shadows and creases too, with the green glow taken off your edges. The clip on the track below shows through, or a colour, picture or blur you pick. "How much" sets how wide a range of shades goes.
- **Cut to the beat** (Music panel, or ask the chat "cut it to the beat" / «قص على الإيقاع»): Qassa finds the beat of your music and moves every cut between clips onto the nearest beat. No clip gets shorter than half a second or longer than its recording; one Undo puts it all back.
- **Search what you said** in all your videos, from the start screen: Arabic letter forms and short vowels don't matter. Pick a result to open the video at that moment.
- **Cover maker** (K, or ask the chat for a thumbnail): Qassa picks sharp, well-lit frames with a face, crops around the face for YouTube (16:9), Reels (9:16) or square, puts big words on it in your brand colour, and saves a picture in Exports.
- **Post kit** (P, or ask the chat "write a description and hashtags"): a title, a description, YouTube chapters and hashtags from what is said in the video, ready to copy. Made by rules right away, or written by the AI on your computer. Arabic and English.
- Read text aloud (More menu or T): type or paste words and an Arabic or English voice reads them at the playhead, on this computer with Piper. Two voices per language, with each voice's licence shown; hear it first, choose the pace. Also in Ask Qassa (read aloud "…").
- Translate captions into English, Arabic, French, Spanish, German, Turkish, Urdu, Persian, Indonesian or Hindi, on your own computer (or with your own AI service). Each line keeps the timing of what was said; switch between the spoken words and the translation any time, and save it as an SRT/VTT file. Also in Ask Qassa ("translate the captions into French", "ترجم الكلام للإنجليزي").
- Hook titles move: pop, slide up or type out (new titles pop in), with numbers and strong words in your brand colour. A progress bar in your accent colour can fill along the top or bottom (right to left for Arabic videos). Make it ready now adds both.
- Studio voice: clean-up now uses DeepFilterNet 3 (built in, nothing to download), which takes noise out far better than before, with three presets: Studio (clear and close), Natural (keeps the room) and Podcast (warm and even). Also in Ask Qassa ("make my voice sound like a podcast").
- Sound effects made by Qassa (whoosh, pop, ding, click, rise, boom), free to post anywhere: add one at the playhead, or a whoosh on every cut to another recording and a pop on every title in one step. Also in Ask Qassa ("add sound effects").
- Export choices: pick where it goes (TikTok, Reels, Shorts, YouTube), 720p, 1080p or 4K, extra shapes (9:16, 1:1, 16:9, each following your face), and also the sound alone, a GIF, a cover picture and a captions file, all in one click.
- Animated captions: word by word (karaoke), pop-in, numbers and strong words in your brand colour, and a fitting emoji above the caption. In the Captions panel and in Ask Qassa ("make the captions animated").
- Captions as a file: save SRT or VTT next to your exports, for YouTube or players that show captions on their own.
- Auto zoom on key words is also a button in the Motion menu.
- **Make it ready** in Ask Qassa: one click removes bad takes, pauses and filler words, makes the video vertical, adds zooms on key words, captions, a hook title and music. **Undo all** takes it all back.
- Auto zooms: short push-ins on numbers, questions and strong words (rules, not AI).
- Ask Qassa: a chat panel that turns requests in English or Arabic into undoable steps.
- Remove bad takes: keeps your last try of a repeated line.
- Basics: crop, turn and mirror; freeze frame; voice-over recording; markers; slideshows from pictures; full screen preview; keyboard shortcuts list.
- Motion: zoom, pan and fade with presets and moments (keyframes).
- Music: original music per mood (calm, chill, upbeat, inspiring, Arabic, drums), written to fit the video's length.
- Stickers with suggestions that match what is said.
- AI models screen: lighter models for computers with less memory, delete downloads, and your own AI service (OpenAI-compatible) for Shorts and Ask Qassa.
- Transitions (fade, dip to black) and clip speed that keeps voices' pitch.
- Look: eight colour presets shown on your own picture, Auto fix and sliders.
- Background: blur, colour or picture behind the person (Robust Video Matting, on your computer).
- Titles (hook, banner, note), brand kit (logo, handle, corner, colour) and four templates.
- Story outline: reorder a talk by parts.
- Honest labels: features that use simple rules say so; Shorts suggestions show how sure Qassa is and why.
- Captions and Shorts run on the graphics card (Vulkan) in Linux builds; `QASSA_NO_GPU=1` turns it off.
- First-click test (Ctrl+Shift+T) for usability testing.
- Next step suggestion, red marks that show what will be cut, and plain-words notes with Undo after each change.

### Changed
- Arabic: the Crop button is now «اقتصاص», so it no longer shares the name «قص» with Cut.

### Not yet verified
- Testing on real home computers (Kubuntu with AMD, CachyOS with NVIDIA) is still to come.
- Real-world accuracy of Arabic captions, quality and speed of AI Shorts, background removal speed, voice clean-up on real noise.
- Windows and macOS builds.

## Milestone v0.5: AI director (2026-12-03)
### Added
- **Shorts**: finds 20 to 60 second moments in a long video with a title and hook. **Make this short** makes a new vertical video from one.
- Quick picks with simple rules, no download needed.

## Milestone v0.4: Ready for Reels (2026-12-03)
### Added
- **Vertical**: one click to 9:16, following the speaker's face.
- **Clean up voice**: less noise, even loudness.
- **Quieter while someone talks**: music dips under speech.

## Milestone v0.3: Auto cut (2026-12-03)
### Added
- **Text** panel: edit the video by deleting words.
- **Remove pauses** and **Remove filler words**.

## Milestone v0.2: Captions (2026-12-03)
### Added
- Captions in Arabic and English, made on your computer with Whisper.
- Three caption looks, place and size; fix words by clicking a line.
- Cairo font bundled so Arabic looks the same everywhere.

## Milestone v0.1: It plays and cuts (2026-12-03)
### Added
- Home screen with your videos; projects save automatically, no save dialogs.
- Start by choosing what you're making (Reels/TikTok/Shorts, YouTube, Square).
- Timeline with picture thumbnails and sound waveforms; cut, delete, move and trim; undo that says what it undoes.
- Preview with sound, per-clip volume, MP4 export.
- Arabic and English interface with right-to-left layout.
- Linux test builds: AppImage, .deb and Flatpak.
