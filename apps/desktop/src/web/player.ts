// Sound while playing, from the engine's own mixer (the same mix as the
// desktop and the exported video), played with the browser's Web Audio.
// The picture follows this clock, like on the desktop.

import type { Engine } from "./engine";
import { TICKS } from "./media";

const CHUNK = 0.25;
const AHEAD = 1.0;

let ctx: AudioContext | null = null;
let startTicks = 0;
let startAt = 0;
let nextChunk = 0;
let timer: number | null = null;
let nodes: AudioBufferSourceNode[] = [];
let running = false;

function context(): AudioContext {
  ctx ??= new AudioContext({ sampleRate: 48_000, latencyHint: "interactive" });
  return ctx;
}

function schedule(engine: Engine): void {
  const c = context();
  const rate = c.sampleRate;
  const frames = Math.round(CHUNK * rate);
  while (startAt + nextChunk * CHUNK < c.currentTime + AHEAD) {
    const at = startAt + nextChunk * CHUNK;
    const startSample = Math.round((startTicks / TICKS) * rate) + nextChunk * frames;
    const mixed = engine.session.mix(startSample, frames, rate);
    const buf = c.createBuffer(2, frames, rate);
    const l = buf.getChannelData(0);
    const r = buf.getChannelData(1);
    for (let i = 0; i < frames; i++) {
      l[i] = mixed[i * 2];
      r[i] = mixed[i * 2 + 1];
    }
    const node = c.createBufferSource();
    node.buffer = buf;
    node.connect(c.destination);
    if (at >= c.currentTime) node.start(at);
    else node.start(c.currentTime, Math.min(CHUNK, c.currentTime - at));
    node.onended = () => {
      nodes = nodes.filter((n) => n !== node);
    };
    nodes.push(node);
    nextChunk++;
  }
}

export function play(engine: Engine, ticks: number): void {
  stop();
  const c = context();
  void c.resume();
  running = true;
  startTicks = Math.max(0, ticks);
  startAt = c.currentTime + 0.05;
  nextChunk = 0;
  schedule(engine);
  timer = window.setInterval(() => schedule(engine), 100);
}

/** The timeline time being heard, or null when not playing. */
export function clock(): number | null {
  if (!running || !ctx) return null;
  const t = ctx.currentTime - startAt;
  return t < 0 ? startTicks : Math.round(startTicks + t * TICKS);
}

/** After an edit: the sound still to come follows it. */
export function follow(engine: Engine): void {
  const now = clock();
  if (now !== null) play(engine, now);
}

export function stop(): void {
  running = false;
  if (timer !== null) window.clearInterval(timer);
  timer = null;
  for (const n of nodes) {
    try {
      n.stop();
    } catch {
      /* already ended */
    }
  }
  nodes = [];
}
