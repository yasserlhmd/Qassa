import type { ChatStep } from "./chatRun";
import { MUSIC_LOW } from "./chatMath";
import type { Cleanup } from "./api";
import { TICKS_PER_SECOND, timelineEnd, type Snapshot, type Timeline } from "./types";

/** Debug mode: investigators look at the project for what can cause the
 * problem someone described, each for one part of the video, all at the
 * same time (they only read, so nothing can clash). Then the findings are
 * ranked into a most likely cause, with the steps that fix it.
 *
 * Root-cause style: symptom → evidence → most likely cause → fix → check.
 * Everything here reads the project only; fixing is a plan for Action mode. */

export type Topic = "sound" | "captions" | "picture" | "size" | "timing" | "files" | "export";
export const TOPICS: Topic[] = ["files", "sound", "captions", "picture", "size", "timing", "export"];

export interface Finding {
  probe: string;
  /** 3 = surely a cause, 2 = likely, 1 = worth knowing. */
  severity: 1 | 2 | 3;
  topic: Topic;
  /** A sentence key for what was found, with its numbers. */
  key: string;
  vars?: Record<string, string | number>;
  /** Steps that fix it in Action mode; empty when only the person can (a missing file). */
  fix: ChatStep[];
}

export interface Probe {
  id: string;
  topic: Topic;
  run: (s: Snapshot, extra: Extra) => Finding[];
}

/** What probes may need beyond the project, fetched once. */
export interface Extra {
  cleanup: Cleanup | null;
}

const sec = (t: number) => t / TICKS_PER_SECOND;
const round1 = (n: number) => Math.round(n * 10) / 10;
const clips = (tl: Timeline) => tl.tracks.flatMap((t) => t.clips);
const videoTracks = (tl: Timeline) => tl.tracks.filter((t) => t.kind === "video");
const hasWords = (tl: Timeline) => Object.keys(tl.transcripts ?? {}).length > 0;
const isMusic = (name: string) => name === "Music";
const voiceClips = (tl: Timeline) =>
  tl.tracks.filter((t) => !isMusic(t.name)).flatMap((t) => t.clips.filter((c) => tl.assets[c.asset]?.hasAudio && tl.assets[c.asset]?.kind !== "image"));

const f = (probe: string, topic: Topic, severity: 1 | 2 | 3, key: string, fix: ChatStep[] = [], vars?: Record<string, string | number>): Finding => ({
  probe,
  topic,
  severity,
  key,
  fix,
  vars,
});

export const PROBES: Probe[] = [
  {
    id: "missing",
    topic: "files",
    run: (s) => (s.missingMedia.length ? [f("missing", "files", 3, "findMissing", [], { n: s.missingMedia.length })] : []),
  },
  {
    id: "noSound",
    topic: "sound",
    run: (s) => (clips(s.timeline).some((c) => s.timeline.assets[c.asset]?.hasAudio) ? [] : [f("noSound", "sound", 3, "findNoSound")]),
  },
  {
    id: "muted",
    topic: "sound",
    run: (s) => {
      const muted = s.timeline.tracks.filter((t) => t.muted && t.clips.length > 0);
      return muted.length ? [f("muted", "sound", 3, "findMuted", [], { n: muted.length })] : [];
    },
  },
  {
    id: "quiet",
    topic: "sound",
    run: (s) => {
      const quiet = clips(s.timeline).filter((c) => s.timeline.assets[c.asset]?.hasAudio && c.volume < 0.3);
      return quiet.length ? [f("quiet", "sound", 2, "findQuiet", [], { n: quiet.length })] : [];
    },
  },
  {
    id: "musicLoud",
    topic: "sound",
    run: (s) => {
      if (!voiceClips(s.timeline).length) return [];
      const music = s.timeline.tracks.filter((t) => isMusic(t.name) && t.clips.length > 0);
      // Music that never dips is the likely cause; music that dips but still
      // sits high (above a quarter) can be turned down further.
      if (music.some((t) => !t.duck)) return [f("musicLoud", "sound", 2, "findMusicLoud", [{ tool: "duck" }])];
      const high = music.some((t) => t.clips.some((c) => c.volume > MUSIC_LOW));
      return high ? [f("musicLoud", "sound", 1, "findMusicLoud", [{ tool: "duck" }])] : [];
    },
  },
  {
    id: "rawVoice",
    topic: "sound",
    run: (s) => {
      const raw = voiceClips(s.timeline).filter((c) => !c.cleanVoice);
      return raw.length ? [f("rawVoice", "sound", 1, "findRawVoice", [{ tool: "cleanVoice" }])] : [];
    },
  },
  {
    id: "noCaptions",
    topic: "captions",
    run: (s) => {
      const tl = s.timeline;
      if (!voiceClips(tl).length) return [];
      if (!hasWords(tl)) return [f("noCaptions", "captions", 2, "findNoWords", [{ tool: "captions", value: "auto" }])];
      if (!tl.captions?.enabled) return [f("noCaptions", "captions", 3, "findCaptionsOff", [{ tool: "captions", value: "auto" }])];
      return [];
    },
  },
  {
    id: "captionLanguage",
    topic: "captions",
    run: (s) => {
      const langs = [...new Set(Object.values(s.timeline.transcripts ?? {}).map((t) => t.language))];
      return langs.length > 1 ? [f("captionLanguage", "captions", 1, "findMixedLanguages", [], { langs: langs.join(", ") })] : [];
    },
  },
  {
    id: "hidden",
    topic: "picture",
    run: (s) => {
      const hidden = s.timeline.tracks.filter((t) => t.hidden && t.clips.length > 0);
      return hidden.length ? [f("hidden", "picture", 3, "findHidden", [], { n: hidden.length })] : [];
    },
  },
  {
    id: "gaps",
    topic: "picture",
    run: (s) => {
      const main = [...(videoTracks(s.timeline)[0]?.clips ?? [])].sort((a, b) => a.start - b.start);
      let gaps = 0;
      let total = 0;
      let at = 0;
      for (const c of main) {
        if (c.start - at > TICKS_PER_SECOND / 10) {
          gaps++;
          total += c.start - at;
        }
        at = Math.max(at, c.start + c.duration);
      }
      return gaps ? [f("gaps", "picture", 2, "findGaps", [], { n: gaps, s: round1(sec(total)) })] : [];
    },
  },
  {
    id: "shape",
    topic: "size",
    run: (s) => {
      const { width, height } = s.timeline.settings;
      const tall = height > width;
      const off = videoTracks(s.timeline)
        .flatMap((t) => t.clips)
        .filter((c) => {
          const a = s.timeline.assets[c.asset];
          if (!a || !a.width || !a.height || c.framing || c.layout) return false;
          return Math.abs(a.width / a.height - width / height) / (width / height) > 0.15;
        });
      if (!off.length) return [];
      return [f("shape", "size", 2, tall ? "findWideInTall" : "findShapeMismatch", tall ? [{ tool: "vertical" }] : [], { n: off.length })];
    },
  },
  {
    id: "tiny",
    topic: "timing",
    run: (s) => {
      const tiny = clips(s.timeline).filter((c) => c.duration < TICKS_PER_SECOND * 0.3);
      return tiny.length ? [f("tiny", "timing", 1, "findTiny", [], { n: tiny.length })] : [];
    },
  },
  {
    id: "speed",
    topic: "timing",
    run: (s) => {
      const odd = clips(s.timeline).filter((c) => (c.speed ?? 1) < 0.75 || (c.speed ?? 1) > 1.75);
      return odd.length ? [f("speed", "timing", 1, "findSpeed", [], { n: odd.length })] : [];
    },
  },
  {
    id: "leftovers",
    topic: "timing",
    run: (_s, x) => {
      const c = x.cleanup;
      if (!c) return [];
      const out: Finding[] = [];
      if (c.pauses.count >= 2) out.push(f("leftovers", "timing", 2, "findPauses", [{ tool: "pauses" }], { n: c.pauses.count, s: round1(sec(c.pauses.saved)) }));
      if (c.fillers.count >= 2) out.push(f("leftovers", "timing", 1, "findFillers", [{ tool: "fillers" }], { n: c.fillers.count }));
      if (c.takes.count >= 1) out.push(f("leftovers", "timing", 1, "findTakes", [{ tool: "takes" }], { n: c.takes.count }));
      return out;
    },
  },
  {
    id: "length",
    topic: "export",
    run: (s) => {
      const { width, height } = s.timeline.settings;
      const long = sec(timelineEnd(s.timeline));
      // Reels, TikTok's default upload and Shorts all take 3 minutes.
      return height > width && long > 180 ? [f("length", "export", 2, "findTooLong", [{ tool: "shorts" }], { s: Math.round(long) })] : [];
    },
  },
];

/** The investigators, one per topic, in the order they show. */
export function investigators(topics: Topic[]): { topic: Topic; probes: Probe[] }[] {
  const wanted = topics.length ? topics : TOPICS;
  // Missing files break everything, so they are always looked at.
  const all = wanted.includes("files") ? wanted : (["files", ...wanted] as Topic[]);
  return TOPICS.filter((t) => all.includes(t)).map((topic) => ({ topic, probes: PROBES.filter((p) => p.topic === topic) }));
}

export interface Report {
  findings: Finding[];
  /** The finding most likely behind the problem, if any. */
  cause: Finding | null;
  /** Steps that fix the likely causes, in run order, without repeats. */
  fix: ChatStep[];
}

/** Ranks what was found: in the part of the video the person talked about
 * first, then by how surely it causes trouble. */
export function report(findings: Finding[], topics: Topic[]): Report {
  const score = (x: Finding) => x.severity * 2 + (topics.includes(x.topic) ? 3 : 0) + (x.topic === "files" ? 4 : 0);
  const ranked = [...findings].sort((a, b) => score(b) - score(a));
  const cause = ranked[0] ?? null;
  const fix: ChatStep[] = [];
  const keys = new Set<string>();
  // The fix covers the cause and anything else as sure, in the topics asked about.
  for (const x of ranked.filter((y) => y === cause || (y.severity >= 2 && (topics.length === 0 || topics.includes(y.topic)))))
    for (const s of x.fix) {
      const k = `${s.tool}:${s.value ?? ""}`;
      if (!keys.has(k)) {
        keys.add(k);
        fix.push(s);
      }
    }
  return { findings: ranked, cause, fix };
}
