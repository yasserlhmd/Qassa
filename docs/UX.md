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

## Where things live (2026-12 layout)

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
- **Home** asks what people have, not which feature they want: "I have footage" (Edit
  my clips, Film with a teleprompter) or "No footage yet" (From an idea, No filming,
  Make an ad, New episode). Then their videos, then Coming up. Search sits in the top
  bar. "What is it for?" offers seven client jobs (talking short, YouTube lesson, vlog,
  quote, podcast clip, product promo, event or wedding film), each setting size and
  captions; plain sizes come after.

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
