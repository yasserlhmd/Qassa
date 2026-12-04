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

## Sources

- Design critique of CapCut for Mac, IXD@Pratt (2025): https://ixd.prattsi.org/2025/09/design-critique-capcut/
- Approachable UX for pro video editing, case study: https://singhams.github.io/portfolio/case-studies/approachable-ux
- Shotcut first-use walkthrough: https://usabilityengineering.github.io/portfolio-Valinora/journal/shotcut.html
- Nielsen Norman Group, Training wheels user interface: https://www.nngroup.com/articles/training-wheels-user-interface/
- Nielsen Norman Group, Progressive disclosure: https://www.nngroup.com/articles/progressive-disclosure/
