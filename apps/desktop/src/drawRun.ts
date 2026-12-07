// Draws a plan's drawn scenes (charts, a picture on a board) on this
// computer just before the plan is placed: each becomes a short silent
// video, the scene's clip. Done after any fitting, so each drawing lasts
// exactly as long as its scene.
import { listen } from "@tauri-apps/api/event";
import { drawApi } from "./api";
import { chartFrames } from "./chartMath";
import type { Frame, ScenePlan } from "./sceneMath";
import { boardTiming, LONGEST_DRAWN, orderStrokes } from "./whiteboardMath";

/** Drawn a little longer than its scene, so the clip never runs out (and starts over) just before the scene ends. */
const SPARE = 0.15;

/** Draws each drawn scene; `progress` hears how far along all of them are
 * (0 to 1). Closed meanwhile (`live` false) or failed: the videos made so
 * far are taken away again and nothing is placed. */
export async function drawScenes(plan: ScenePlan, frame: Frame, live: () => boolean = () => true, progress?: (p: number) => void): Promise<ScenePlan> {
  const drawn = plan.scenes.filter((s) => s.draw);
  if (drawn.length === 0) return plan;
  // Checked before anything is drawn, so the words say why (the panel checks the words' length before the voice is made too).
  if (drawn.some((s) => s.seconds + SPARE > LONGEST_DRAWN)) throw "scenes:drawLong";
  const made: string[] = [];
  let done = 0;
  const unlisten = progress ? await listen<{ progress: number }>("drawing-progress", (e) => progress((done + e.payload.progress) / drawn.length)).catch(() => null) : null;
  try {
    const scenes = [];
    for (const scene of plan.scenes) {
      const d = scene.draw;
      if (!d) {
        scenes.push(scene);
        continue;
      }
      if (!live()) throw "scenes:stopped";
      let path: string;
      if (d.kind === "chart") {
        path = await drawApi.svgVideo(chartFrames(d.chart, frame.w, frame.h), frame.w, frame.h, scene.seconds + SPARE);
      } else {
        const timed = boardTiming(orderStrokes(d.strokes, d.rtl), scene.seconds, d.parts);
        path = await drawApi.boardVideo({ strokes: timed, seconds: scene.seconds + SPARE, back: d.look.back, ink: d.look.ink, box: d.box, pen: d.pen, photo: d.photo }, frame.w, frame.h);
      }
      made.push(path);
      done++;
      const { draw: _, ...rest } = scene;
      void _;
      scenes.push({ ...rest, clip: { path, from: 0, box: null, volume: 0 } });
    }
    if (!live()) throw "scenes:stopped";
    return { ...plan, scenes };
  } catch (e) {
    await forgetDrawn(made);
    throw e;
  } finally {
    unlisten?.();
  }
}

/** The drawn videos in a plan (to take away when it was never placed). */
export const drawnPaths = (plan: ScenePlan) => plan.scenes.flatMap((s) => (s.clip && /[\\/]drawing-[^\\/]*\.mp4$/.test(s.clip.path) ? [s.clip.path] : []));

/** Takes away drawn videos that were never placed (never fails). */
export async function forgetDrawn(paths: string[]): Promise<void> {
  if (paths.length) await drawApi.forget(paths).catch(() => {});
}
