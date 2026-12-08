// Exporting in the browser: the engine draws every frame and mixes the
// sound exactly as on the desktop; the browser's own encoders (WebCodecs)
// compress them, and mp4-muxer (MIT) writes the MP4. The file is then
// downloaded; nothing is uploaded.

import { ArrayBufferTarget, Muxer } from "mp4-muxer";
import type { Engine } from "./engine";
import { setPlaying } from "./media";

export interface Progress { (p: number): boolean }

/** H.264 profiles worth trying, best first, for a picture of `w` x `h`. */
function videoCodecs(w: number, h: number): string[] {
  const level = w * h > 2_228_224 ? "33" : "28";
  return [`avc1.6400${level}`, `avc1.4d00${level}`, `avc1.4200${level}`];
}

async function pickVideo(w: number, h: number, fps: number, bitrate: number): Promise<VideoEncoderConfig> {
  if (typeof VideoEncoder === "undefined") throw new Error("This browser cannot make videos (no WebCodecs). Try a recent Chrome, Edge or Firefox, or the desktop app.");
  for (const codec of videoCodecs(w, h)) {
    for (const hardwareAcceleration of ["prefer-hardware", "no-preference"] as const) {
      const config: VideoEncoderConfig = { codec, width: w, height: h, bitrate, framerate: fps, hardwareAcceleration, avc: { format: "avc" } };
      const ok = await VideoEncoder.isConfigSupported(config).catch(() => null);
      if (ok?.supported) return config;
    }
  }
  throw new Error("This browser cannot make H.264 videos. Try a recent Chrome or Edge, or the desktop app.");
}

async function pickAudio(rate: number): Promise<{ config: AudioEncoderConfig; muxCodec: "aac" | "opus" } | null> {
  if (typeof AudioEncoder === "undefined") return null;
  const tries: [string, "aac" | "opus"][] = [["mp4a.40.2", "aac"], ["opus", "opus"]];
  for (const [codec, muxCodec] of tries) {
    const config: AudioEncoderConfig = { codec, sampleRate: rate, numberOfChannels: 2, bitrate: 192_000 };
    const ok = await AudioEncoder.isConfigSupported(config).catch(() => null);
    if (ok?.supported) return { config, muxCodec };
  }
  return null;
}

/** Makes the MP4. `size` is the short side to export at (null: the project's own). */
export async function exportVideo(engine: Engine, size: number | null, progress: Progress): Promise<Blob> {
  setPlaying(false);
  let w = 0;
  let h = 0;
  if (size) {
    const s = (engine.snapshot() as { timeline: { settings: { width: number; height: number } } }).timeline.settings;
    const scale = size / Math.min(s.width, s.height);
    if (scale < 1) {
      w = Math.round((s.width * scale) / 2) * 2;
      h = Math.round((s.height * scale) / 2) * 2;
    }
  }
  const ex = engine.exporter(w, h);
  try {
    const width = ex.width;
    const height = ex.height;
    const fps = ex.fps;
    const rate = ex.sampleRate;
    const bitrate = Math.max(1_500_000, Math.round(0.13 * width * height * fps));
    const vconf = await pickVideo(width, height, fps, bitrate);
    const audio = await pickAudio(rate);
    const target = new ArrayBufferTarget();
    const muxer = new Muxer({
      target,
      video: { codec: "avc", width, height, frameRate: fps },
      audio: audio ? { codec: audio.muxCodec, numberOfChannels: 2, sampleRate: rate } : undefined,
      fastStart: "in-memory",
      firstTimestampBehavior: "offset",
    });
    let failed: Error | null = null;
    const venc = new VideoEncoder({ output: (c, m) => muxer.addVideoChunk(c, m), error: (e) => (failed = e) });
    venc.configure(vconf);
    const aenc = audio ? new AudioEncoder({ output: (c, m) => muxer.addAudioChunk(c, m), error: (e) => (failed = e) }) : null;
    aenc?.configure(audio!.config);

    // Measuring loudness: the first tenth of the bar, as on the desktop.
    if (!progress(0)) throw new Error("cancelled");
    ex.prepareSound();
    const frames = ex.frames;
    const keyEvery = Math.max(1, Math.round(fps * 2));
    let samplesDone = 0;
    for (let i = 0; i < frames; i++) {
      if (failed) throw failed;
      const ts = Math.round((ex.frameTime(i) / 705_600_000) * 1e6);
      const next = Math.round((ex.frameTime(i + 1) / 705_600_000) * 1e6);
      const rgba = await engine.drawn(() => ex.frame(i));
      const frame = new VideoFrame(rgba as Uint8Array<ArrayBuffer>, { format: "RGBA", codedWidth: width, codedHeight: height, timestamp: ts, duration: next - ts });
      venc.encode(frame, { keyFrame: i % keyEvery === 0 });
      frame.close();
      if (aenc) {
        const sound = ex.sound(i);
        const n = sound.length / 2;
        if (n > 0) {
          const data = new AudioData({ format: "f32", sampleRate: rate, numberOfFrames: n, numberOfChannels: 2, timestamp: Math.round((samplesDone / rate) * 1e6), data: sound as Float32Array<ArrayBuffer> });
          aenc.encode(data);
          data.close();
          samplesDone += n;
        }
      }
      while (venc.encodeQueueSize > 4) await new Promise((r) => setTimeout(r, 1));
      if (!progress(0.1 + (0.9 * (i + 1)) / frames)) throw new Error("cancelled");
    }
    await venc.flush();
    await aenc?.flush();
    if (failed) throw failed;
    muxer.finalize();
    venc.close();
    aenc?.close();
    return new Blob([target.buffer], { type: "video/mp4" });
  } finally {
    ex.free();
  }
}

/** Saves a file to the person's Downloads (the browser asks where, if set to). */
export function download(blob: Blob, name: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 60_000);
}
