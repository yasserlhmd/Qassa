import { listen } from "@tauri-apps/api/event";
import { MoreOptions } from "./MoreOptions";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useLang, useT, type Key } from "../i18n";
import { FITS, STRENGTHS, STYLE_EXTENSION, partsOn, styleFileName, styleName, type StyleCard, type Strength } from "../styleMath";
import type { Snapshot } from "../types";
import { StyleIcon } from "./Icons";

const VIDEO_EXTENSIONS = ["mp4", "mov", "mkv", "webm", "avi", "m4v"];
const STRENGTH_NAMES: Record<Strength, Key> = { light: "styleLight", match: "styleMatch", strong: "styleStrong" };

/** Side panel: pick a ready-made style or copy one from a video the creator
 * likes, see it as plain sentences, switch parts off, and apply it as one
 * undo step. Styles can be saved and shared as small files. */
export function StylePanel(p: { onSnap: (s: Snapshot) => void; onError: (e: unknown) => void; onClose: () => void }) {
  const t = useT();
  const { lang } = useLang();
  const [presets, setPresets] = useState<StyleCard[]>([]);
  const [picked, setPicked] = useState<StyleCard | null>(null);
  // A copied or opened style, even one carrying a preset's id.
  const [own, setOwn] = useState(false);
  const [off, setOff] = useState<Set<string>>(new Set());
  const [strength, setStrength] = useState<Strength>("match");
  const [study, setStudy] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const alive = useRef(true);
  const ownRef = useRef(false);
  ownRef.current = own;

  useEffect(() => {
    alive.current = true;
    api
      .stylePresets(lang)
      .then((all) => {
        if (!alive.current) return;
        setPresets(all);
        setPicked((old) => (!old ? (all[0] ?? null) : ownRef.current ? old : (all.find((c) => c.recipe.id === old.recipe.id) ?? old)));
      })
      .catch(p.onError);
    return () => {
      alive.current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lang]);

  // A copied or opened style keeps its sentences in the app's language.
  useEffect(() => {
    if (!picked || !ownRef.current) return;
    api
      .styleDescribe(picked.recipe, lang)
      .then((lines) => alive.current && setPicked((c) => (c ? { ...c, lines } : c)))
      .catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lang]);

  // Stop a study if the panel closes.
  useEffect(() => () => void api.styleStop().catch(() => {}), []);

  function choose(card: StyleCard, mine = false) {
    setPicked(card);
    setOwn(mine);
    setOff(new Set());
    setNote(null);
  }

  async function copyFrom() {
    const path = await open({ multiple: false, filters: [{ name: t("styleVideos"), extensions: VIDEO_EXTENSIONS }] });
    if (typeof path !== "string") return;
    setStudy(0);
    setNote(null);
    const stop = await listen<number>("style-progress", (e) => setStudy(e.payload));
    try {
      const card = await api.styleStudy(path, lang);
      if (alive.current) {
        choose(card, true);
        setNote(t("styleLearnt"));
      }
    } catch (e) {
      if (alive.current && String(e) !== "Stopped.") p.onError(e);
    } finally {
      stop();
      if (alive.current) setStudy(null);
    }
  }

  async function apply() {
    if (!picked) return;
    setBusy(true);
    setNote(null);
    try {
      const { snap, applied } = await api.styleApply(picked.recipe, strength, partsOn(picked.lines, off));
      p.onSnap(snap);
      setNote(applied.commands > 0 || applied.music ? t("styleApplied") : t("styleNothing"));
    } catch (e) {
      p.onError(e);
    } finally {
      setBusy(false);
    }
  }

  async function saveStyle() {
    if (!picked) return;
    const path = await save({ defaultPath: styleFileName(picked.recipe, lang), filters: [{ name: t("styleFiles"), extensions: [STYLE_EXTENSION] }] });
    if (!path) return;
    try {
      await api.styleSave(picked.recipe, path);
      setNote(t("styleSaved"));
    } catch (e) {
      p.onError(e);
    }
  }

  async function openStyle() {
    const path = await open({ multiple: false, filters: [{ name: t("styleFiles"), extensions: [STYLE_EXTENSION] }] });
    if (typeof path !== "string") return;
    try {
      choose(await api.styleOpen(path, lang), true);
    } catch (e) {
      p.onError(e);
    }
  }

  const studying = study !== null;
  return (
    <aside className="side-panel style-panel" data-testid="style-panel" aria-label={t("style")}>
      <div className="panel-head">
        <span className="panel-title icon-text">
          <StyleIcon />
          {t("style")}
        </span>
        <button className="ghost icon-only" onClick={p.onClose} title={t("close")}>
          ✕
        </button>
      </div>
      <div className="panel-body">
        <p className="panel-note">{t("styleIntro")}</p>
        {studying ? (
          <div className="style-study" data-testid="style-studying">
            <div className="field-label">{t("styleStudying")}</div>
            <div className="progress">
              <div className="progress-bar" style={{ width: `${Math.round((study ?? 0) * 100)}%` }} />
            </div>
            <button className="ghost" onClick={() => api.styleStop().catch(p.onError)}>
              {t("musicStop")}
            </button>
          </div>
        ) : (
          <button onClick={copyFrom} disabled={busy} data-testid="style-copy">
            {t("styleCopyFrom")}
          </button>
        )}
        <p className="panel-note">{t("stylePrivate")}</p>

        <div className="field-label">{t("styleReady")}</div>
        <div className="style-list" role="list">
          {presets.map((c, i) => {
            const on = !own && picked?.recipe.id === c.recipe.id;
            return (
              <button
                key={c.recipe.id}
                role="listitem"
                className={on ? "style-pick on" : "style-pick"}
                onClick={() => choose(c)}
                aria-pressed={on}
                disabled={studying}
                data-style={c.recipe.id}
              >
                <span className="style-name">{styleName(c.recipe, lang)}</span>
                {i < FITS && <span className="style-fits">{t("styleFits")}</span>}
              </button>
            );
          })}
        </div>

        {picked && (
          <div className="style-card" data-testid="style-card">
            <div className="field-label">{own ? t("styleCopied") : styleName(picked.recipe, lang)}</div>
            <button className="primary" onClick={apply} disabled={busy || studying || partsOn(picked.lines, off).length === 0} data-testid="style-apply">
              {busy ? t("styleApplying") : t("styleApply")}
            </button>
            <MoreOptions id="style" hint="styleMoreHint">
              <p className="panel-note">{t("styleCardNote")}</p>
              {picked.lines.map((l) => (
                <label key={l.id} className="switch style-line" data-part={l.id}>
                  <input
                    type="checkbox"
                    checked={l.on && !off.has(l.id)}
                    disabled={!l.on || busy}
                    onChange={(e) =>
                      setOff((o) => {
                        const n = new Set(o);
                        if (e.target.checked) n.delete(l.id);
                        else n.add(l.id);
                        return n;
                      })
                    }
                  />
                  <span>{l.text}</span>
                </label>
              ))}
              <div className="field-label">{t("styleStrength")}</div>
              <div className="chips" role="radiogroup" aria-label={t("styleStrength")}>
                {STRENGTHS.map((s) => (
                  <button key={s} className={strength === s ? "chip on" : "chip"} onClick={() => setStrength(s)} role="radio" aria-checked={strength === s} data-strength={s}>
                    {t(STRENGTH_NAMES[s])}
                  </button>
                ))}
              </div>
            </MoreOptions>
          </div>
        )}
        {note && (
          <p className="panel-note" data-testid="style-note" role="status">
            {note}
          </p>
        )}
        <div className="style-files">
          <button className="ghost" onClick={saveStyle} disabled={!picked || studying} data-testid="style-save">
            {t("styleSave")}
          </button>
          <button className="ghost" onClick={openStyle} disabled={studying} data-testid="style-open">
            {t("styleOpen")}
          </button>
        </div>
      </div>
    </aside>
  );
}
