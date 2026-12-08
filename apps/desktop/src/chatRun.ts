import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { beatError, captionsNeed, MUSIC_LOW } from "./chatMath";
import { PLAIN as PLAIN_LOOK, PRESETS as LOOKS } from "./lookMath";
import { preset, toSource } from "./motionMath";
import { MOVES_3D, PICKS, RAMP_PRESETS, findPlugin, move3d, newParticles, newStep, rampPreset, type Move3d } from "./advancedMath";
import { newTitle } from "./titlesMath";
import { looksArabic } from "./speakMath";
import { allJoinClips } from "./transitionMath";
import { coverClip, giveVoice, newestVoiceClip, newSceneSpan, stageAt, voiceClipAt } from "./stageMath";
import { TICKS_PER_SECOND, timelineEnd, type CaptionLook, type Clip, type Command, type ParticleKind, type PickPreset, type RampPreset, type Snapshot, type Time } from "./types";

/** Chat with Qassa: running the steps a request became, one at a time, with
 * the same edits the buttons make. Every step that changes the video is one
 * undo step, so "Undo all" is just that many undos. */

export interface ChatStep {
  tool: string;
  value?: string;
}
export interface ChatPlan {
  steps: ChatStep[];
  unknown: string[];
  by: "rules" | "ai";
}

export interface RunContext {
  snap: () => Snapshot;
  playhead: () => Time;
  update: (s: Snapshot) => void;
  openPanel: (p: "shorts") => void;
  /** Opens the post kit window. */
  openPostKit: () => void;
  /** Opens the cover maker. */
  openCover: () => void;
  exportVideo: () => Promise<void>;
  freeze: () => Promise<void>;
  marker: () => Promise<void>;
  /** Background masks are being made: tell the background button. */
  onMasks: () => void;
}

export type StepResult = { ok: true; undoable: boolean; note?: string } | { ok: false; error: string };

const pictureClips = (s: Snapshot) => s.timeline.tracks.filter((t) => t.kind === "video").flatMap((t) => t.clips);
const allClips = (s: Snapshot) => s.timeline.tracks.flatMap((t) => t.clips);
const hasWords = (s: Snapshot) => Object.keys(s.timeline.transcripts ?? {}).length > 0;

/** Waits for one background job's "done" event. */
function waitFor(event: string, start: () => Promise<void>): Promise<{ error: string | null; cancelled?: boolean }> {
  return new Promise((resolve, reject) => {
    let off: (() => void) | null = null;
    listen<{ error: string | null; cancelled?: boolean }>(event, (e) => {
      off?.();
      resolve(e.payload);
    }).then((f) => {
      off = f;
      start().catch((err) => {
        f();
        reject(err);
      });
    });
  });
}

async function exec(ctx: RunContext, command: Command) {
  ctx.update(await api.execute(command));
}

/** Writes down the words (and makes captions from them). Null when it worked. */
async function writeWords(ctx: RunContext, language: string | null): Promise<StepResult | null> {
  const r = await waitFor("captions-done", () => api.addCaptions(language));
  if (r.error) return { ok: false, error: r.error };
  if (r.cancelled) return { ok: false, error: "stopped" };
  ctx.update(await api.getProject());
  return null;
}

/** The clip showing at the playhead on the top picture track, else the first. */
function clipHere(s: Snapshot, at: Time): Clip | undefined {
  const pics = pictureClips(s);
  return pics.find((c) => c.start <= at && at < c.start + c.duration) ?? pics[0];
}

/** The clip the last "read aloud" step made, so a 3D character can speak it. */
let lastSpoken: string | undefined;

export async function runStep(step: ChatStep, ctx: RunContext): Promise<StepResult> {
  const s = ctx.snap();
  const v = step.value ?? "";
  const done = (undoable = true, note?: string): StepResult => ({ ok: true, undoable, note });
  try {
    switch (step.tool) {
      case "takes":
      case "pauses":
      case "fillers": {
        if (!hasWords(s)) {
          // Listening first is what anyone would do: the cut needs the words.
          const r = await writeWords(ctx, null);
          if (r) return r;
        }
        const sum = await api.cleanupSummary();
        const n = sum[step.tool].count;
        if (n === 0) return done(false, "nothingFound");
        ctx.update(await (step.tool === "takes" ? api.removeTakes() : step.tool === "pauses" ? api.removePauses() : api.removeFillers()));
        return done(true, `found:${n}`);
      }
      case "listen":
        // Written down once for every step after it that needs the words.
        if (hasWords(s)) return done(false, "alreadyThere");
        return (await writeWords(ctx, v === "ar" || v === "en" ? v : null)) ?? done();
      case "duck": {
        const music = s.timeline.tracks.filter((t) => t.name === "Music" && t.clips.length > 0);
        if (music.length === 0) return { ok: false, error: "needMusic" };
        if (music.some((t) => !t.duck)) {
          await exec(ctx, { command: "duckTracks", tracks: music.map((t) => t.id), duck: true });
          return done();
        }
        // It already dips under the voice: turn the music itself down instead.
        const loud = music.flatMap((t) => t.clips).filter((c) => c.volume > MUSIC_LOW);
        if (loud.length === 0) return done(false, "alreadyThere");
        await exec(ctx, { command: "setVolume", clips: loud.map((c) => c.id), volume: MUSIC_LOW * 0.8 });
        return done();
      }
      case "captions": {
        const want = v === "ar" || v === "en" ? v : null;
        if (hasWords(s) && s.timeline.captions) {
          const need = captionsNeed(s.timeline, want);
          if (need === "ok") return done(false, "alreadyThere");
          if (need === "translate") {
            // Words in another language (English speech, Arabic captions asked for): translate them.
            const r = await waitFor("translate-done", () => api.translateCaptions(want ?? "en"));
            if (r.error) return { ok: false, error: r.error };
            if (r.cancelled) return { ok: false, error: "stopped" };
            ctx.update(await api.getProject());
          }
          const now = ctx.snap().timeline.captions ?? s.timeline.captions;
          const translated = need === "original" ? false : need === "enable" ? now.translated : true;
          await exec(ctx, { command: "setCaptionStyle", style: { ...now, enabled: true, translated } } as Command);
          return done();
        }
        return (await writeWords(ctx, v === "ar" || v === "en" ? v : null)) ?? done();
      }
      case "translate": {
        if (!hasWords(s)) {
          const r = await writeWords(ctx, null);
          if (r) return r;
        }
        const to = v || "en";
        const r = await waitFor("translate-done", () => api.translateCaptions(to));
        if (r.error) return { ok: false, error: r.error };
        if (r.cancelled) return { ok: false, error: "stopped" };
        ctx.update(await api.getProject());
        return done();
      }
      case "speak": {
        const text = v.trim();
        if (!text) return { ok: false, error: "needSpeakWords" };
        const voices = await api.ttsVoices();
        const voice = voices.find((x) => x.language === (looksArabic(text) ? "ar" : "en")) ?? voices[0];
        const r = await waitFor("tts-done", () => api.ttsSpeak(text, voice.id, 1, ctx.playhead()));
        if (r.error) return { ok: false, error: r.error };
        if (r.cancelled) return { ok: false, error: "stopped" };
        const after = await api.getProject();
        lastSpoken = newestVoiceClip(s, after);
        ctx.update(after);
        return done();
      }
      case "captionStyle": {
        const style = { ...s.timeline.captions, enabled: true };
        const changed =
          v === "animated" ? { ...style, animation: "words" as const, keywords: true, emoji: true } : { ...style, look: (v === "boxed" || v === "yellow" ? v : "pop") as CaptionLook };
        await exec(ctx, { command: "setCaptionStyle", style: changed });
        return done();
      }
      case "vertical": {
        const r = await waitFor("reframe-done", () => api.makeVertical());
        if (r.error) return { ok: false, error: r.error };
        if (r.cancelled) return { ok: false, error: "stopped" };
        ctx.update(await api.getProject());
        return done();
      }
      case "cleanVoice": {
        const clips = allClips(s).filter((c) => s.timeline.assets[c.asset]?.hasAudio).map((c) => c.id);
        if (clips.length === 0) return { ok: false, error: "noSound" };
        const voice = v === "studio" || v === "natural" || v === "podcast" ? v : undefined;
        await exec(ctx, { command: "cleanVoice", clips, clean: true, voice });
        api.prepareVoice().catch(() => {});
        return done();
      }
      case "progressBar": {
        const place = v === "top" ? "top" : "bottom";
        if (s.timeline.progress?.place === place) return done(false, "alreadyThere");
        await exec(ctx, { command: "setProgressBar", bar: { place } });
        return done();
      }
      case "sfx": {
        const r = await api.addSoundEffects();
        ctx.update(r.snap);
        return r.placed > 0 ? done(true, `found:${r.placed}`) : done(false, "nothingFound");
      }
      case "beatCut": {
        try {
          const r = await api.cutToBeats();
          ctx.update(r.snap);
          return done(true, `bpm:${Math.round(r.bpm)}`);
        } catch (e) {
          const why = beatError(e);
          if (why) return { ok: false, error: why };
          throw e;
        }
      }
      case "music": {
        ctx.update(await api.addMusic(v || "calm", 1));
        return done();
      }
      case "title": {
        let text = v.trim();
        if (!text) {
          // The first words said make a fair first hook; the person can edit it.
          const words = hasWords(s) ? (await api.transcriptWords()).slice(0, 7).map((w) => w.text.trim()) : [];
          text = words.join(" ");
        }
        if (!text) return { ok: false, error: "needTitleWords" };
        const id = await api.newId("title");
        await exec(ctx, { command: "addTitle", title: newTitle(id, text, 0, "hook", 3, timelineEnd(s.timeline), "pop") });
        return done();
      }
      case "look": {
        const clips = pictureClips(s);
        if (clips.length === 0) return { ok: false, error: "noPicture" };
        if (v === "auto") {
          const each = await Promise.all(clips.map((c) => api.autoLook(c.id)));
          await exec(ctx, { command: "setLook", clips: clips.map((c) => c.id), look: null, each });
        } else {
          const p = LOOKS.find((l) => l.id === v) ?? LOOKS[0];
          await exec(ctx, { command: "setLook", clips: clips.map((c) => c.id), look: p.look });
        }
        return done();
      }
      case "speed": {
        const speed = Math.min(3, Math.max(0.5, Number(v) || 1.5));
        const clips = allClips(s).filter((c) => s.timeline.assets[c.asset]?.kind !== "image").map((c) => c.id);
        await exec(ctx, { command: "setSpeed", clips, speed });
        return done();
      }
      case "transitions": {
        const clips = allJoinClips(s.timeline.tracks);
        if (clips.length === 0) return done(false, "noCuts");
        const transition = v === "none" ? null : { kind: v === "dip" ? ("dip" as const) : ("fade" as const), duration: Math.round(0.5 * TICKS_PER_SECOND) };
        await exec(ctx, { command: "setTransition", clips, transition });
        return done();
      }
      case "fadeIn":
      case "fadeOut": {
        const pics = pictureClips(s).sort((a, b) => a.start - b.start);
        const c = step.tool === "fadeIn" ? pics[0] : pics[pics.length - 1];
        if (!c) return { ok: false, error: "noPicture" };
        await exec(ctx, { command: "setMotion", clip: c.id, motion: preset(step.tool, c, ctx.playhead(), c.motion) });
        return done();
      }
      case "zoomIn":
      case "punchIn": {
        const c = clipHere(s, ctx.playhead());
        if (!c) return { ok: false, error: "noPicture" };
        await exec(ctx, { command: "setMotion", clip: c.id, motion: preset(step.tool, c, ctx.playhead(), c.motion) });
        return done();
      }
      case "autoZoom": {
        if (!hasWords(s)) {
          const r = await writeWords(ctx, null);
          if (r) return r;
        }
        const depth = ctx.snap().undoDepth;
        await exec(ctx, { command: "autoZoom" });
        return ctx.snap().undoDepth > depth ? done() : done(false, "nothingFound");
      }
      case "background": {
        const clips = pictureClips(s).filter((c) => s.timeline.assets[c.asset]?.kind === "video").map((c) => c.id);
        if (clips.length === 0) return { ok: false, error: "noPicture" };
        const colours: Record<string, string> = { black: "#000000", white: "#ffffff", green: "#00b140" };
        const backdrop = colours[v] ? { kind: "color" as const, color: colours[v] } : { kind: "blur" as const };
        await exec(ctx, { command: "setBackdrop", clips, backdrop });
        api.prepareBackground().catch(() => {});
        ctx.onMasks();
        return done(true, "backgroundWorking");
      }
      case "steady": {
        const clips = pictureClips(s).filter((c) => s.timeline.assets[c.asset]?.kind === "video").map((c) => c.id);
        if (clips.length === 0) return { ok: false, error: "noPicture" };
        await exec(ctx, { command: "setSteady", clips, steady: true });
        api.prepareSteady().catch(() => {});
        ctx.onMasks();
        return done(true, "steadyWorking");
      }
      case "greenScreen": {
        const clips = pictureClips(s).filter((c) => s.timeline.assets[c.asset]?.kind === "video").map((c) => c.id);
        if (clips.length === 0) return { ok: false, error: "noPicture" };
        await exec(ctx, { command: "setGreenScreen", clips, key: { color: v === "blue" ? "#0047bb" : "#00b140", strength: 0.5 } });
        return done();
      }
      case "speedCurve": {
        const c = clipHere(s, ctx.playhead());
        if (!c || s.timeline.assets[c.asset]?.kind !== "video") return { ok: false, error: "noVideo" };
        if (v === "off") {
          if (!c.ramp) return done(false, "alreadyThere");
          await exec(ctx, { command: "setRamp", clip: c.id, ramp: null });
          return done();
        }
        const p = (RAMP_PRESETS as string[]).includes(v) ? (v as RampPreset) : "bullet";
        await exec(ctx, { command: "setRamp", clip: c.id, ramp: rampPreset(p, c.sourceIn, toSource(c, c.start + c.duration)) });
        return done();
      }
      case "move3d": {
        const c = clipHere(s, ctx.playhead());
        if (!c) return { ok: false, error: "noPicture" };
        const m: Move3d = (MOVES_3D as string[]).includes(v) ? (v as Move3d) : "float";
        await exec(ctx, { command: "setMotion", clip: c.id, motion: move3d(m, c.sourceIn, toSource(c, c.start + c.duration)) });
        return done();
      }
      case "colourStep": {
        const clips = pictureClips(s);
        if (clips.length === 0) return { ok: false, error: "noPicture" };
        const target: PickPreset = v in PICKS ? (v as PickPreset) : "sky";
        // One step on every clip, after what each already has: one undo step.
        const each = clips.map((c) => {
          const look = c.look ?? PLAIN_LOOK;
          return { ...look, nodes: [...(look.nodes ?? []), newStep(target)].slice(-12) };
        });
        await exec(ctx, { command: "setLook", clips: clips.map((c) => c.id), look: null, each });
        return done();
      }
      case "particles": {
        const kinds: ParticleKind[] = ["confetti", "snow", "sparkles", "bubbles", "rain", "hearts", "dust", "embers"];
        const kind = kinds.includes(v as ParticleKind) ? (v as ParticleKind) : "sparkles";
        const id = await api.newId("particles");
        await exec(ctx, { command: "addParticles", particles: newParticles(id, kind, ctx.playhead(), timelineEnd(s.timeline)) });
        return done();
      }
      case "pin": {
        // The words showing at the playhead, else the last title added.
        const at = ctx.playhead();
        const titles = s.timeline.titles ?? [];
        const here = titles.filter((x) => x.start <= at && at < x.start + x.duration);
        const target = here[here.length - 1] ?? titles[titles.length - 1];
        if (!target) return { ok: false, error: "needTitle" };
        ctx.update(await api.pinTo(target.id, null, v === "face"));
        return done(true, "pinned");
      }
      case "group": {
        const at = ctx.playhead();
        const here = allClips(s).filter((c) => c.start <= at && at < c.start + c.duration && !s.timeline.assets[c.asset]?.path.startsWith("group:"));
        if (here.length < 2) return { ok: false, error: "needTwoClips" };
        ctx.update(await api.groupClips(here.map((c) => c.id)));
        return done();
      }
      case "ungroup": {
        const groups = allClips(s).filter((c) => s.timeline.assets[c.asset]?.path.startsWith("group:"));
        const at = ctx.playhead();
        const one = groups.find((c) => c.start <= at && at < c.start + c.duration) ?? groups[0];
        if (!one) return done(false, "nothingFound");
        ctx.update(await api.ungroup(one.id));
        return done();
      }
      case "plugin": {
        const all = await api.listPlugins();
        const info = findPlugin(all, v);
        if (!info) return { ok: false, error: "noPlugin" };
        const c = info.kind === "video" ? clipHere(s, ctx.playhead()) : allClips(s).find((x) => x.start <= ctx.playhead() && ctx.playhead() < x.start + x.duration && s.timeline.assets[x.asset]?.hasAudio) ?? allClips(s).find((x) => s.timeline.assets[x.asset]?.hasAudio);
        if (!c) return { ok: false, error: info.kind === "video" ? "noPicture" : "noSound" };
        const now = c.plugins ?? [];
        if (now.some((u) => u.id === info.id && !u.off)) return done(false, "alreadyThere");
        await exec(ctx, { command: "setPlugins", clips: [c.id], plugins: [...now.filter((u) => u.id !== info.id), { id: info.id }].slice(-8) });
        return done();
      }
      case "shorts":
        ctx.openPanel("shorts");
        return done(false, "shortsOpened");
      case "postKit":
        if (!hasWords(s)) {
          const r = await writeWords(ctx, null);
          if (r) return r;
        }
        ctx.openPostKit();
        return done(false, "postKitOpened");
      case "cover":
        ctx.openCover();
        return done(false, "coverOpened");
      case "freeze":
        await ctx.freeze();
        return done();
      case "marker":
        await ctx.marker();
        return done();
      case "scene3d": {
        // Edit the scene under the playhead, or make a new one there.
        const tl = s.timeline;
        const here = stageAt(tl, ctx.playhead());
        const span = newSceneSpan(tl, ctx.playhead());
        const id = here?.id ?? (await api.newId("stage"));
        const r = await api.stageUnderstand(v, here ?? null, id, span.at, span.seconds);
        const voice = lastSpoken ?? voiceClipAt(tl, r.stage.start);
        lastSpoken = undefined;
        const stage = coverClip(giveVoice(r.stage, voice), tl, voice);
        if (here && !r.changed && stage === r.stage) return done(false, r.unknown.length ? `unknown:${r.unknown.join(", ")}` : "alreadyThere");
        await exec(ctx, here ? { command: "editStage", stage } : { command: "addStage", stage });
        return done(true, r.unknown.length ? `unknown:${r.unknown.join(", ")}` : here ? "sceneChanged" : "sceneMade");
      }
      case "export":
        await ctx.exportVideo();
        return done(false);
      default:
        return { ok: false, error: "unknownTool" };
    }
  } catch (e) {
    return { ok: false, error: String(e) };
  }
}
