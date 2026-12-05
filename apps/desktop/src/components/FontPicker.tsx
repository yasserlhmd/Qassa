import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type FontInfo, type FontProgress } from "../api";
import { useLang, useT } from "../i18n";
import { faceName, fontValue, fontsToShow, isPicked } from "../fontMath";

/** Fonts already loaded into the app (to show their names in them). */
const loaded = new Map<string, Promise<boolean>>();

/** Loads a font on the computer into the app, once; false if it can't be. */
function loadFace(id: string): Promise<boolean> {
  if (typeof FontFace === "undefined" || typeof document === "undefined" || !document.fonts) return Promise.resolve(false);
  let p = loaded.get(id);
  if (!p) {
    p = api
      .fontFile(id)
      .then((buf) => new FontFace(faceName(id), buf).load())
      .then((face) => {
        document.fonts.add(face);
        return true;
      })
      .catch(() => {
        loaded.delete(id);
        return false;
      });
    loaded.set(id, p);
  }
  return p;
}

interface Props {
  /** The caption style's font now (unset: the built-in one). */
  font: string | undefined;
  /** The project's words are Arabic: only fonts with Arabic letters. */
  arabic: boolean;
  onPick: (font: string | undefined) => void;
  onError: (e: unknown) => void;
}

/** Picks the font of the video's words. Fonts other than the built-in one
 * download the first time they are picked. */
export function FontPicker(p: Props) {
  const t = useT();
  const { lang } = useLang();
  const [fonts, setFonts] = useState<FontInfo[]>([]);
  const [shown, setShown] = useState<Set<string>>(new Set());
  const [downloading, setDownloading] = useState<Record<string, number>>({});
  /** Fonts whose last download failed: picking them again retries. */
  const [failed, setFailed] = useState<Set<string>>(new Set());
  const { onError } = p;

  useEffect(() => {
    api.fontsList().then(setFonts, onError);
    const un = listen<FontProgress>("font-download", (e) => {
      setDownloading((d) => (e.payload.id in d ? { ...d, [e.payload.id]: e.payload.progress } : d));
    });
    return () => {
      un.then((f) => f());
    };
  }, [onError]);

  // Each font on the computer shows its name in itself.
  useEffect(() => {
    for (const f of fonts) {
      if ((f.builtIn || f.downloaded) && !shown.has(f.id)) {
        loadFace(f.id).then((ok) => ok && setShown((s) => new Set(s).add(f.id)));
      }
    }
  }, [fonts, shown]);

  async function pick(f: FontInfo) {
    if (f.id in downloading) return;
    if (!f.builtIn && !f.downloaded) {
      setDownloading((d) => ({ ...d, [f.id]: 0 }));
      setFailed((s) => (s.has(f.id) ? new Set([...s].filter((x) => x !== f.id)) : s));
      try {
        const got = await api.fontDownload(f.id);
        setFonts((all) => all.map((x) => (x.id === got.id ? got : x)));
      } catch (e) {
        setFailed((s) => new Set(s).add(f.id));
        onError(e);
        return;
      } finally {
        setDownloading((d) => {
          const { [f.id]: _, ...rest } = d;
          return rest;
        });
      }
    }
    p.onPick(fontValue(f));
  }

  const list = fontsToShow(fonts, p.arabic);
  if (list.length === 0) return null;
  return (
    <>
      <div className="field-label">{t("fontTitle")}</div>
      <div className="chips font-picker" data-testid="font-picker">
        {list.map((f) => {
          const progress = downloading[f.id];
          const busy = progress !== undefined;
          const state = busy ? "downloading" : f.builtIn ? "builtIn" : f.downloaded ? "downloaded" : failed.has(f.id) ? "retry" : "download";
          const on = isPicked(f, p.font);
          return (
            <button
              key={f.id}
              className={`chip font-chip${on ? " on" : ""}`}
              onClick={() => pick(f)}
              disabled={busy}
              aria-pressed={on}
              data-font={f.id}
              data-state={state}
              title={state === "download" ? t("fontDownloadHint") : state === "retry" ? t("fontRetryHint") : undefined}
            >
              <span className="font-name" style={shown.has(f.id) ? { fontFamily: `"${faceName(f.id)}", sans-serif` } : undefined}>
                {lang === "ar" ? f.name.ar : f.name.en}
              </span>
              {state === "builtIn" ? (
                <span className="font-download" data-state={state}>{t("fontBuiltIn")}</span>
              ) : state === "downloading" ? (
                <span className="font-download" data-state={state}>{t("fontDownloading", { n: Math.round(progress * 100) })}</span>
              ) : state === "download" ? (
                <span className="font-download" data-state={state} aria-label={t("fontDownloadHint")}>↓</span>
              ) : state === "retry" ? (
                <span className="font-download" data-state={state}>{t("fontRetry")}</span>
              ) : null}
              {!f.arabic && <span className="font-download">{t("fontEnglishOnly")}</span>}
            </button>
          );
        })}
      </div>
    </>
  );
}
