// The Rust engine, compiled to WebAssembly (crates/qassa-web), and the
// loop that feeds it pictures: draw, see which pictures were missing,
// fetch them with the browser's video tools, draw again.

import init, { WebSession, closeCopy, openCopy, pushAudio, pushFrame, takeWanted, thumbnails, waveform, type WebExporter } from "./pkg/qassa_web.js";
import * as media from "./media";

export interface WebMedia { kind: media.Kind; duration: number; width: number; height: number; fps: number | null; hasAudio: boolean }

export class Engine {
  readonly session = new WebSession();
  /** Draws are done one at a time: fetching pictures is shared. */
  private queue: Promise<unknown> = Promise.resolve();
  /** Checks run one at a time too, beside the draws. */
  private checks: Promise<unknown> = Promise.resolve();

  register(path: string, m: WebMedia): void {
    this.session.register(path, JSON.stringify(m));
  }
  pushFrame(path: string, ticks: number, w: number, h: number, data: Uint8Array): void {
    pushFrame(path, ticks, w, h, data);
  }
  pushAudio(path: string, rate: number, samples: Float32Array): void {
    pushAudio(path, rate, samples);
  }

  snapshot(): unknown {
    return JSON.parse(this.session.snapshot());
  }

  /** Runs `draw` until every picture it needs has been fetched (a few rounds at most). */
  async drawn<T>(draw: () => T): Promise<T> {
    const run = this.queue.then(async () => {
      let out = draw();
      for (let round = 0; round < 3; round++) {
        const wanted = JSON.parse(takeWanted()) as [string, number][];
        if (wanted.length === 0) break;
        await Promise.all(wanted.map(([p, t]) => media.grab(this, p, t)));
        out = draw();
      }
      takeWanted();
      return out;
    });
    this.queue = run.catch(() => {});
    return run;
  }

  /** Runs a check on one file that looks at many of its pictures. It works
   * on a copy, outside the queue, so the video on screen never waits. */
  checked<T>(path: string, check: () => T): Promise<T> {
    const run = this.checks.then(async () => {
      const copy = openCopy(path);
      const pictures = copy ? await media.openPictures(this, path, copy).catch(() => null) : null;
      try {
        if (!pictures) return await this.drawn(check);
        check();
        for (const [, t] of JSON.parse(takeWanted()) as [string, number][]) await pictures.grab(t);
        const out = check();
        takeWanted();
        return out;
      } finally {
        pictures?.close();
        closeCopy(path);
      }
    });
    this.checks = run.catch(() => {});
    return run;
  }

  render(ticks: number, w: number, h: number): Promise<Uint8Array> {
    return this.drawn(() => this.session.render(ticks, w, h));
  }

  exporter(w = 0, h = 0): WebExporter {
    return this.session.exporter(w, h);
  }

  thumbnails(path: string, duration: number, height: number): Promise<Uint8Array> {
    return this.drawn(() => thumbnails(path, duration, height));
  }

  waveform(path: string): Uint8Array {
    return waveform(path);
  }
}

let ready: Promise<Engine> | null = null;

/** Loads the engine once (about 6 MB to download, compressed). */
export function engine(): Promise<Engine> {
  ready ??= (async () => {
    await init({ module_or_path: new URL("./pkg/qassa_web_bg.wasm", import.meta.url) });
    return new Engine();
  })();
  return ready;
}
