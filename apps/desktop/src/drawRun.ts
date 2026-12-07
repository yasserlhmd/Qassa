// Draws a plan's drawn scenes (charts, a picture on a board) on this
// computer just before the plan is placed: each becomes a short silent
// video, the scene's clip. Done after any fitting, so each drawing lasts
// exactly as long as its scene.
import { drawApi } from "./api";
import { chartFrames } from "./chartMath";
import type { Frame, ScenePlan } from "./sceneMath";
import { boardTiming, orderStrokes } from "./whiteboardMath";

/** Drawn a little longer than its scene, so the clip never runs out (and starts over) just before the scene ends. */
const SPARE = 0.15;

export async function drawScenes(plan: ScenePlan, frame: Frame, live: () => boolean = () => true): Promise<ScenePlan> {
  const scenes = [];
  for (const scene of plan.scenes) {
    const d = scene.draw;
    if (!d || !live()) {
      scenes.push(scene);
      continue;
    }
    let path: string;
    if (d.kind === "chart") {
      path = await drawApi.svgVideo(chartFrames(d.chart, frame.w, frame.h), frame.w, frame.h, scene.seconds + SPARE);
    } else {
      const timed = boardTiming(orderStrokes(d.strokes, d.rtl), scene.seconds, d.parts);
      path = await drawApi.boardVideo({ strokes: timed, seconds: scene.seconds + SPARE, back: d.look.back, ink: d.look.ink, box: d.box, pen: d.pen, photo: d.photo }, frame.w, frame.h);
    }
    const { draw: _, ...rest } = scene;
    void _;
    scenes.push({ ...rest, clip: { path, from: 0, box: null, volume: 0 } });
  }
  return { ...plan, scenes };
}
