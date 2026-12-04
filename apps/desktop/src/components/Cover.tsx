import { useEffect, useRef, useState } from "react";
import { api, type CoverMoment, type CoverShape } from "../api";
import { useT, type Key } from "../i18n";
import { formatClock } from "../types";

const SHAPES: { shape: CoverShape; name: Key }[] = [
  { shape: "wide", name: "coverWide" },
  { shape: "tall", name: "coverTall" },
  { shape: "square", name: "coverSquare" },
];

function pngUrl(bytes: ArrayBuffer): string {
  return URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
}

/** The cover maker: pick a frame, write big words, save it as a picture. */
export function Cover(p: { start: string; onError: (e: unknown) => void; onClose: () => void }) {
  const t = useT();
  const handlers = useRef(p);
  handlers.current = p;
  const [moments, setMoments] = useState<CoverMoment[] | null>(null);
  const [thumbs, setThumbs] = useState<string[]>([]);
  const [pick, setPick] = useState(0);
  const [text, setText] = useState(p.start);
  const [shape, setShape] = useState<CoverShape>("wide");
  const [top, setTop] = useState(false);
  const [preview, setPreview] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);

  // The frames to choose from, once.
  useEffect(() => {
    let urls: string[] = [];
    api.coverMoments().then(
      async (ms) => {
        setMoments(ms);
        for (const m of ms) {
          const url = pngUrl(await api.coverPreview(m.at, "", "wide", false));
          urls = [...urls, url];
          setThumbs(urls);
        }
      },
      (e) => {
        handlers.current.onError(e);
        handlers.current.onClose();
      },
    );
    return () => urls.forEach((u) => URL.revokeObjectURL(u));
  }, []);

  // The cover as it will look, a moment after each change.
  const at = moments?.[pick]?.at;
  useEffect(() => {
    if (at === undefined) return;
    let url: string | null = null;
    let live = true;
    const id = setTimeout(() => {
      api.coverPreview(at, text, shape, top).then((bytes) => {
        if (!live) return;
        url = pngUrl(bytes);
        setPreview(url);
      }, handlers.current.onError);
    }, 250);
    setSaved(null);
    return () => {
      live = false;
      clearTimeout(id);
      if (url) URL.revokeObjectURL(url);
    };
  }, [at, text, shape, top]);

  async function save() {
    if (at === undefined) return;
    setSaving(true);
    try {
      setSaved(await api.saveCover(at, text, shape, top));
    } catch (e) {
      p.onError(e);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && !saving && p.onClose()}>
      <div className="modal cover-modal" role="dialog" aria-label={t("coverTitle")} data-testid="cover-modal">
        <h2>{t("coverTitle")}</h2>
        {moments === null ? (
          <p className="panel-note" data-testid="cover-looking">{t("coverLooking")}</p>
        ) : (
          <>
            <div className="field-label">{t("coverPick")}</div>
            <div className="cover-frames">
              {moments.map((m, i) => (
                <button key={m.at} className={i === pick ? "cover-frame on" : "cover-frame"} onClick={() => setPick(i)} title={formatClock(m.at)} data-testid="cover-frame">
                  {thumbs[i] ? <img src={thumbs[i]} alt={formatClock(m.at)} /> : <span>{formatClock(m.at)}</span>}
                </button>
              ))}
            </div>
            <div className="cover-preview" data-shape={shape}>
              {preview && <img src={preview} alt={t("coverTitle")} data-testid="cover-preview" />}
            </div>
            <input dir="auto" value={text} placeholder={t("coverWords")} onChange={(e) => setText(e.target.value)} maxLength={80} data-testid="cover-text" />
            <div className="chips">
              {SHAPES.map((s) => (
                <button key={s.shape} className={shape === s.shape ? "chip on" : "chip"} onClick={() => setShape(s.shape)} data-cover-shape={s.shape}>
                  {t(s.name)}
                </button>
              ))}
              <button className={top ? "chip on" : "chip"} onClick={() => setTop((x) => !x)} data-testid="cover-top">
                {t(top ? "coverWordsTop" : "coverWordsBottom")}
              </button>
            </div>
            {saved && (
              <p className="panel-note" data-testid="cover-saved">
                {t("coverSaved", { file: saved.split(/[\\/]/).pop() ?? saved })}
              </p>
            )}
          </>
        )}
        <div className="modal-row">
          <button className="ghost" onClick={p.onClose} disabled={saving}>
            {t("close")}
          </button>
          <button className="primary" onClick={save} disabled={saving || at === undefined} data-testid="cover-save">
            {t("coverSave")}
          </button>
        </div>
      </div>
    </div>
  );
}
