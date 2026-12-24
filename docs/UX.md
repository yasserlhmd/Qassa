# Qassa UX principles

Qassa is for creators who have never used a video editor. These principles come from
published critiques and usability studies of CapCut, Shotcut and pro editors, from
Nielsen Norman Group's research on "training wheels" interfaces, and from how phone
editors (CapCut, InShot) became the default for beginners. Sources are at the end.

## What confuses beginners (from the research)

- **Hidden next steps.** Subtle "drag here" hints get missed. A greyed-out button
  with no reason given leaves people stuck. Dragging is often the key action, but
  nothing on screen looks draggable.
- **Pro vocabulary.** "Source monitor", "gain", "ripple" and "track" mean nothing to
  newcomers, and labels that don't match people's mental model send them to the wrong
  panel.
- **Silent destruction.** Dropping a clip on another one overwrites it without warning.
  Gaps appear and nobody knows why.
- **Undo anxiety.** People don't know what Undo will undo.
- **Settings up front.** Aspect ratio and export format are asked for (or silently
  assumed) before people know what they mean. Platform presets are rarely noticed.
- **Too much at once.** In one study, creative professionals new to video gave up after
  minutes and went back to iMovie.

## What works

- Big, labelled first actions ("New video", "Add clips"). Imports appear at once.
- **Training wheels.** Start with a small set of features and reveal more later. In
  Nielsen's summary of the studies, beginners were 21–26% faster, learned 21–69% more,
  and later became faster experts than people who saw everything from day one.
- **Forcing functions.** Make wrong moves impossible instead of warning about them,
  for example audio can't go on a video track.
- **Showing effects on the clip itself**, rather than in a separate panel.

## Qassa's rules

1. **Ask what they're making, not technical settings.** A new video starts with
   "Reels / TikTok / Shorts", "YouTube" or "Square". Qassa picks the size, frame rate
   and export settings from that answer.
2. **Never ask where to save.** Projects live in a Qassa folder and save
   continuously. The home screen lists recent videos with thumbnails, the way phone
   apps do. "Save" and "Open" are not words a beginner needs.
3. **One obvious next step on every screen.** The empty editor is one big drop area.
   With clips added, Play and Export stand out.
4. **Plain words, with icons labelled.** "Cut" not "Split", "Delete" not "Ripple
   delete", "Volume" not "Gain". Every button has a tooltip that names its key.
5. **Actions appear where the clip is.** Selecting a clip shows a small action bar
   (Cut here, Delete, later Volume, Speed, Captions), like CapCut's bottom bar. Nothing
   is hidden in menus.
6. **A magnetic main track.** Deleting closes the gap, and dropping clips never
   overwrites. Extra tracks (overlays, music) appear only when they're used.
7. **Undo says what it undoes.** "Undo cut". Undo is always one click away.
8. **Training wheels.** The first version shows the basics only. Zoom, frame-accurate
   time and track controls stay out of sight until they're needed.
9. **Teach in place, once.** Three short tips on first use, each pointing at the real
   control, then never again.
10. **Arabic is first-class.** Arabic and English UI, with right-to-left layout in
    Arabic. Time on the timeline still flows left to right, as it does in every
    editor, so that playback stays intuitive.
11. **Natural, not technical.** Soft surfaces, generous spacing, friendly empty states,
    and thumbnails on clips. Time reads as `0:07`, not `00:00:07:12`.

12. **Essentials first, the rest one click away.** A panel or popover shows at most
    three to five controls: the ones most videos need. Everything else sits in a
    closed **More options** section (`components/MoreOptions.tsx`) with a short hint of
    what is inside, and its defaults are good enough that most people never open it.
    Open or closed is remembered per panel. In the editor the same idea is the jobs
    rail (see "Where things live"): one job's tools at a time, never more than five.
    (Training wheels and progressive disclosure, see the Nielsen Norman Group sources
    below: beginners are faster and learn more, and later become faster experts than
    people who saw everything from day one.)
13. **Set up once, out of the way.** Things set once (brand kit, AI models, your devices,
    what this computer can do) live under **Settings**, not on the screens where videos
    are made. The language switch stays visible, so someone who can't read the current
    language can always find it.
14. **New features follow 12 and 13.** A new panel names its essential controls in its
    first lines, puts the rest in More options, and adds a plain-words hint. A new
    one-time setting goes in Settings. No technical words in the visible layer.

## Chat first (2026-12-22)

Qassa opens like a coding assistant, not like an editor: one message box, "What are we
making?", and nothing else to learn. Making a video is a conversation; the tools are
still all there, one click away.

- **One video is one chat.** The side list holds the videos, newest first, with **New
  video** on top, search in what was said, and Settings at the bottom. Opening a video
  brings its conversation back (`src/chatStore.ts`, kept on the device only, the last 40
  messages of the last 60 videos). On a phone or a narrow window the list is a drawer.
- **The opening screen** has the message box, four example requests, and the last videos.
  The **+** in the box adds clips and holds the other ways to start (From an idea, No
  filming, Make an ad, Teleprompter, New episode, Coming up, an empty video). Clips
  dropped on the page wait in the box as chips until the message says what to do.
- **What a message means** is read by plain word rules, English and Arabic, at once and
  with no model (`src/intent.ts`): an edit, a new video from an idea, a maker, opening a
  video, a complaint to look into, or just talk. An edit without clips asks for the clips
  and runs when they arrive. An idea becomes a short chat: make it for me or I'll film it,
  the script as a card to change, then the video.
- **The video from one sentence** (`crates/qassa-draft`): every line is a scene with a
  painted moving background, a fitting icon that draws itself (`src/cardMath.ts`), and a
  fade. In the script card each line shows its scene; under it the person picks colours,
  what is behind the words (painted, own photos, free photos online after a yes) and a
  voice. The points come from an AI when one is ready, else from a small list for everyday
  subjects (`crates/qassa-director/src/tips.rs`), else from three short lines to fill in.
  It plays as soon as it is made.
- **The browser version** says on its opening screen what works there and what needs the
  desktop app, before anyone looks for it.
- **A video opens as a chat beside the picture** (`data-view="chat"`): conversation on one
  side, the picture, Play and a slim timeline on the other. On a phone the picture stays
  on top and the chat is under it. **Edit by hand** switches to every tool ("Where things
  live" below) and **Chat** switches back; Qassa remembers which one is preferred.
- **The box works like the ones people know:** Enter sends, Shift+Enter makes a new line,
  **/** lists everything Qassa can do, and the
  send button becomes Stop while it works. "yes", "undo" and "play" work as words.
- **Every answer ends somewhere:** what was done and checked, Undo all, choices that fit
  the step (another mood, another look), and up to three things worth doing next.
- **Plan first** is where it starts; **Just do it** runs at once. **Find a problem** looks
  into a complaint.
- Every ready-made request (`src/slashRequests.json`) is tested against the planner in
  both languages, so a button never asks for something Qassa does not understand.

## Where things live (2026-12 layout)

This is the **Edit by hand** view.

Every tool has exactly one place, chosen by the job an editor is doing for a client,
in the order a video is made (`src/toolsMath.ts`, tested in `__tests__/tools.test.ts`):

| Rail job | Tools | Typical client ask |
| --- | --- | --- |
| **Media** | Library, Scenes (no filming), 3D scene | "Add B-roll", "I have no footage of that" |
| **Edit** | Edit by words, Shorts, Vertical, Freeze, Marker | "Tighten it", "Cut me three Reels from the podcast" |
| **Text** | Captions, Titles (and stickers) | "Captions in Arabic", "a hook in the first 2 s" |
| **Audio** | Music, Voice-over, Read aloud, New voice, Match lips | "Music under my voice", "fix my mic" |
| **Look** | Colour, Background, Style, Effects | "Make it warm", "remove the background" |
| **Publish** | Ready check, Cover, Post text, Check clips | "Ready for Instagram today" |

- **Clip tools** (Layout, Crop, Motion, Speed, Volume, Cut, Delete) change the clip
  picked on the timeline, so they always sit together on the other side of Play, with
  their keys. They are not in any job.
- **Add clips** is the bar's main button in every job.
- **Three ways to work, side by side.** By hand: pick a job, use its tools. With Qassa:
  **Do it for me** at the end of the rail hands the current job to Ask Qassa as a
  *plan* (nothing changes until "Do it"). Both: run the plan, then fine-tune by hand;
  every step is one Undo. Tools Qassa's AI does are marked with a small spark.
- Opening a panel from anywhere (Next step, Ask Qassa) switches the rail to its job, so
  people learn where a tool lives by using it. The ⋯ menu keeps only view tools
  (full screen, keyboard shortcuts).
- **Starting** a video is the opening chat (see "Chat first"). "What is it for?" (an empty
  video) offers seven client jobs (talking short, YouTube lesson, vlog, quote, podcast
  clip, product promo, event or wedding film), each setting size and captions; plain sizes
  come after.

### Beginners (people who know nothing about editing)

- **First edit in one click.** On a first video, once the tips are done and nothing has
  been added yet (no words, titles or music), a card above the picture offers "Make a
  first edit": Qassa plans cuts, captions, a hook title and music, the person sees the
  plan and presses Do it, then fine-tunes by hand. Shown until used or turned down once.
- **Tips teach the layout, not keys:** watch (Play), pick a job (rail), change a clip
  (clip tools, Undo brings anything back), or "Do it for me".
- **Clip tools say why they wait:** "Pick a clip to change it" beside them on wide screens.
- The **Next step** chip stays the guide through the rest (words, pauses, export).

## Ask Qassa's modes

- **Plan** (where it starts, marked "Start here") lists the smallest steps and changes
  nothing until **Do it**. Steps can be unticked, and typing more adds to the plan.
- **Action** runs exactly the plan shown (or a typed request straight away). A live
  checklist says what is done, what runs **now** and what is **next**, and every step is
  checked afterwards ("Checked: the video is 3 s shorter").
- **Debug** investigates a described problem ("the music drowns my voice") and gives the
  most likely cause, what else was found, and a fix that runs in Action.
- Under the hood, **helpers** (Cutting, Words, Sound, Picture, Sharing) each do their own
  steps in order; helpers work at the same time when nothing they touch overlaps, and
  heavy jobs on the device run one at a time. The model (built-in or your own key) only
  decides *what* to do; the app decides how, so plans behave the same with either.
- Evidence: plan-then-act and visible progress reduce uncertainty about automation
  (Nielsen Norman Group on visibility of system status; Amershi et al., "Guidelines for
  Human-AI Interaction", CHI 2019: make clear what the system will do, support efficient
  correction, show why it did something).

## Sources

- Design critique of CapCut for Mac, IXD@Pratt (2025): https://ixd.prattsi.org/2025/09/design-critique-capcut/
- Approachable UX for pro video editing, case study: https://singhams.github.io/portfolio/case-studies/approachable-ux
- Shotcut first-use walkthrough: https://usabilityengineering.github.io/portfolio-Valinora/journal/shotcut.html
- Nielsen Norman Group, Training wheels user interface: https://www.nngroup.com/articles/training-wheels-user-interface/
- Nielsen Norman Group, Progressive disclosure: https://www.nngroup.com/articles/progressive-disclosure/
- Nielsen Norman Group, Visibility of system status: https://www.nngroup.com/articles/visibility-system-status/
- Amershi et al., Guidelines for Human-AI Interaction (CHI 2019): https://www.microsoft.com/en-us/research/publication/guidelines-for-human-ai-interaction/
