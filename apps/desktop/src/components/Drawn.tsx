import { useEffect, useMemo, useState } from "react";
import { useLang, useT, type Key } from "../i18n";
import { chartSvg, chartMotion, type ChartKind, type ChartSpec } from "../chartMath";
import { ICON_MOTIONS, iconLabel, searchIcons, type IconMotion } from "../iconMath";
import { boardSvg, boardTiming, orderStrokes, type BoardLook, type Stroke } from "../whiteboardMath";
import type { Frame, WaveBox } from "../sceneMath";
import { IconArt } from "./IconArt";

export const CHART_KEYS: Record<ChartKind, Key> = { bars: "chartBars", line: "chartLine", pie: "chartPie", big: "chartBig" };

/** A drawing built here (chartMath, whiteboardMath), shown inline. */
function SvgArt(p: { svg: string; className?: string; testId?: string }) {
  // Every word in it is escaped where the SVG is made.
  return <span className={p.className ?? "nf-art"} data-testid={p.testId} dangerouslySetInnerHTML={{ __html: p.svg }} />;
}

/** The chart as it ends (or, `moving`, drawing itself again and again). */
export function ChartPreview(p: { spec: ChartSpec; frame: Frame; moving?: boolean; testId?: string }) {
  const t = useClock(p.moving ? chartMotion(p.spec.kind) + 1.2 : 0);
  const at = p.moving ? t : 60;
  const svg = useMemo(() => chartSvg(p.spec, p.frame.w, p.frame.h, at), [p.spec, p.frame, at]);
  return <SvgArt svg={svg.replace(/width="\d+" height="\d+"/, 'width="100%" height="100%"')} testId={p.testId} />;
}

/** The picture's lines drawn on the board, as it ends (or drawing itself). */
export function BoardPreview(p: { strokes: Stroke[]; look: BoardLook; frame: Frame; box: WaveBox; rtl: boolean; moving?: boolean; testId?: string }) {
  const seconds = 4;
  const timed = useMemo(() => boardTiming(orderStrokes(p.strokes, p.rtl), seconds), [p.strokes, p.rtl]);
  const t = useClock(p.moving ? seconds + 1 : 0);
  const svg = useMemo(() => boardSvg(timed, p.moving ? t : seconds, p.look, p.frame, p.box), [timed, t, p.moving, p.look, p.frame, p.box]);
  return <SvgArt svg={svg} testId={p.testId} />;
}

/** Seconds since shown, starting again every `loop` seconds (0: stays at 0). */
function useClock(loop: number): number {
  const [t, setT] = useState(0);
  useEffect(() => {
    if (!loop) return;
    let raf = 0;
    const start = performance.now();
    const tick = () => {
      setT(((performance.now() - start) / 1000) % loop);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [loop]);
  return t;
}

/** Find a moving icon by a word, in English or Arabic, and pick how it moves. */
export function IconPicker(p: { value: string | null; onPick: (name: string | null) => void; motion?: IconMotion; onMotion?: (m: IconMotion) => void; colour?: string; allowNone?: boolean; most?: number }) {
  const t = useT();
  const { lang } = useLang();
  const [query, setQuery] = useState("");
  const found = useMemo(() => searchIcons(query, p.most ?? 18), [query, p.most]);
  return (
    <div className="ad-q icon-picker" data-testid="icon-picker">
      <input className="text-input" dir="auto" value={query} onChange={(e) => setQuery(e.target.value)} placeholder={t("nfIconSearchHint")} aria-label={t("nfIconSearch")} data-testid="icon-search" />
      <div className="icon-grid" role="radiogroup" aria-label={t("nfIcon")}>
        {p.allowNone && (
          <button role="radio" aria-checked={p.value === null} className={`icon-tile none${p.value === null ? " on" : ""}`} onClick={() => p.onPick(null)} title={t("nfIconNone")} data-testid="icon-none">
            ∅
          </button>
        )}
        {found.map((name) => (
          <button key={name} role="radio" aria-checked={p.value === name} className={`icon-tile${p.value === name ? " on" : ""}`} onClick={() => p.onPick(name)} title={iconLabel(name, lang)} aria-label={iconLabel(name, lang)} data-icon={name} data-testid="icon-tile">
            <IconArt name={name} size={24} colour={p.colour} />
          </button>
        ))}
      </div>
      {found.length === 0 && <p className="panel-note">{t("nfIconNoMatch")}</p>}
      {p.value && p.onMotion && (
        <div className="chips" role="radiogroup" aria-label={t("nfIconMotion")}>
          {ICON_MOTIONS.map((m) => (
            <button key={m} role="radio" aria-checked={p.motion === m} className={`chip mini${p.motion === m ? " on" : ""}`} onClick={() => p.onMotion?.(m)} data-testid={`icon-motion-${m}`}>
              {t(`iconMotion_${m}` as Key)}
            </button>
          ))}
        </div>
      )}
      <p className="panel-note">{t("iconsLicence")}</p>
    </div>
  );
}
