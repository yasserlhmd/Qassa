import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { makeApi, sceneApi } from "../api";
import { useT } from "../i18n";
import { mentionsProduct, partReady, type MakeKind, type MakeState } from "../makeMath";
import type { Frame } from "../sceneMath";
import type { StockPick } from "./StockPicker";

function Thumb(p: { path: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let live = true;
    sceneApi.preview({ kind: "photo", path: p.path }, null, 96, 96).then(
      (img) => {
        const c = ref.current;
        if (!live || !c) return;
        c.width = img.width;
        c.height = img.height;
        c.getContext("2d")?.putImageData(img, 0, 0);
      },
      () => {},
    );
    return () => {
      live = false;
    };
  }, [p.path]);
  return <canvas ref={ref} width={96} height={96} />;
}

/**
 * "Make a picture for this scene": a picture (or, on a strong graphics card,
 * a short clip) made on this computer from the words typed, behind the
 * scenes like a found picture, marked as made with AI. In an ad it makes the
 * place or the mood only: words that name the product are refused.
 */
export function MadePicker(p: {
  words: string;
  /** What an ad sells (its name, brand and words); null when not an ad. */
  ad: string | null;
  state: MakeState | null;
  frame: Frame;
  picked: StockPick[];
  onPicked: (picks: StockPick[]) => void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const [words, setWords] = useState(p.ad === null ? p.words : "");
  const [kind, setKind] = useState<MakeKind>("picture");
  const [progress, setProgress] = useState<number | null>(null);
  const [refused, setRefused] = useState(false);
  useEffect(() => setWords(p.ad === null ? p.words : ""), [p.words, p.ad]);
  useEffect(() => {
    const un = listen<{ kind: MakeKind; stage: string; progress: number }>("make-progress", (e) => {
      if (e.payload.stage === "make" && (e.payload.kind === "picture" || e.payload.kind === "clip")) setProgress(e.payload.progress);
    });
    return () => {
      un.then((f) => f());
    };
  }, []);
  const clipReady = partReady(p.state, "clip");
  const made = p.picked.filter((x) => x.made);

  async function make() {
    const w = words.trim();
    if (!w) return;
    // The same rule as the app's side: an ad never gets a made product.
    if (p.ad !== null && mentionsProduct(w, p.ad)) {
      setRefused(true);
      return;
    }
    setRefused(false);
    setProgress(0);
    try {
      const k = kind === "clip" && clipReady ? "clip" : "picture";
      const got = await (k === "clip" ? makeApi.clip : makeApi.picture)(w, "photo", p.ad, p.frame.w, p.frame.h);
      p.onPicked([...p.picked, { path: got.path, credit: got.credit, seconds: k === "clip" ? got.seconds : 0, id: `made:${got.path}`, made: got.mark }]);
    } catch (e) {
      if (String(e) === "make:product") setRefused(true);
      else if (String(e) !== "make:cancelled") p.onError(e);
    } finally {
      setProgress(null);
    }
  }

  return (
    <div className="ad-q nf-make" data-testid="nf-made-picker">
      <div className="field-label strong">{t("nfMakeTitle")}</div>
      <div className="ad-row">
        <input
          className="text-input grow" dir="auto" value={words} onChange={(e) => { setWords(e.target.value); setRefused(false); }}
          onKeyDown={(e) => e.key === "Enter" && progress === null && make()}
          placeholder={p.ad !== null ? t("nfMakeHintAd") : t("nfMakeWords")} aria-label={t("nfMakeWords")} data-testid="nf-make-words"
        />
        {progress === null ? (
          <button className="soft" onClick={make} disabled={!words.trim()} data-testid="nf-make-go">
            {t("nfMakeButton")}
          </button>
        ) : (
          <button className="soft" onClick={() => makeApi.cancel().catch(() => {})} data-testid="nf-make-stop">
            {t("makeStop")}
          </button>
        )}
      </div>
      {clipReady && (
        <div className="chips" role="radiogroup" aria-label={t("nfMakeTitle")}>
          {(["picture", "clip"] as const).map((k) => (
            <button key={k} role="radio" aria-checked={kind === k} className={`chip${kind === k ? " on" : ""}`} onClick={() => setKind(k)} data-testid={`nf-make-${k}`}>
              {t(k === "picture" ? "nfMakeKindPicture" : "nfMakeKindClip")}
            </button>
          ))}
        </div>
      )}
      {progress !== null && (
        <p className="panel-note" data-testid="nf-make-progress">
          {t("nfMakeMaking", { n: String(Math.round(progress * 100)) })}
        </p>
      )}
      {refused && (
        <p className="panel-note warn" role="alert" data-testid="nf-make-refused">
          {t("nfMakeRefused")}
        </p>
      )}
      {made.length > 0 && (
        <div className="nf-made" data-testid="nf-made">
          {made.map((m) => (
            <span key={m.id} className="nf-made-item" data-testid="nf-made-item" title={m.credit.title}>
              {m.seconds ? <span className="nf-stock-blank" style={{ width: 64, height: 64, display: "block" }} /> : <Thumb path={m.path} />}
              <span className="nf-made-badge">AI</span>
              <button className="ai-delete" aria-label={t("makeRemove")} onClick={() => p.onPicked(p.picked.filter((x) => x.id !== m.id))}>
                ×
              </button>
            </span>
          ))}
        </div>
      )}
      <p className="panel-note">{p.ad !== null ? t("nfMakeAdNote") : t("nfMakeAiNote")}</p>
    </div>
  );
}
