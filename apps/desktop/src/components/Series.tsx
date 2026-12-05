import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type VideoFormat } from "../api";
import { useLang, useT, type Key } from "../i18n";
import { PRESETS } from "../lookMath";
import { TEMPLATES } from "../titlesMath";
import { blankSeries, cardLabel, episodeNumber, episodeTitle, partFile, titleAfter, type Series, type SeriesPart } from "../seriesMath";
import type { LibraryItem, Snapshot } from "../types";
import { MoreOptions } from "./MoreOptions";

/** Your series: each one remembers its opening, ending, look and caption
 * style, and counts the episodes. "New episode" starts the next one with
 * all of that in place. */
export function SeriesPanel(p: { onClose: () => void; onOpen: (snap: Snapshot) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const { lang } = useLang();
  const { onError } = p;
  const [list, setList] = useState<Series[] | null>(null);
  const [editing, setEditing] = useState<Series | null>(null);
  const [episode, setEpisode] = useState<{ s: Series; number: number; title: string } | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api.seriesList().then(setList, (e) => {
      setList([]);
      onError(e);
    });
  }, [onError]);

  const startEpisode = (s: Series) => setEpisode({ s, number: s.next, title: episodeTitle(s.next, s.lang) });

  async function make() {
    if (!episode || busy) return;
    setBusy(true);
    try {
      p.onOpen(await api.seriesNewEpisode(episode.s.id, episode.number, episode.title.trim()));
    } catch (e) {
      onError(e);
      setBusy(false);
    }
  }

  async function save(s: Series) {
    try {
      setList(await api.seriesSave(s));
      setEditing(null);
    } catch (e) {
      onError(e);
    }
  }

  async function remove(s: Series) {
    try {
      setList(await api.seriesDelete(s.id));
      setEditing(null);
    } catch (e) {
      onError(e);
    }
  }

  return (
    <div className="modal-backdrop" onClick={p.onClose}>
      <div className="modal series-modal" onClick={(e) => e.stopPropagation()} role="dialog" aria-label={t("seriesTitle")} data-testid="series-modal">
        {episode ? (
          <>
            <div className="modal-title">{t("seriesEpisodeOf", { name: episode.s.name })}</div>
            <label className="field">
              <span className="field-label">{t("seriesNumber")}</span>
              <input
                type="number"
                min={1}
                value={episode.number}
                onChange={(e) => {
                  const n = episodeNumber(e.target.value);
                  setEpisode({ ...episode, number: n, title: titleAfter(episode.title, episode.number, n, episode.s.lang) });
                }}
                data-testid="episode-number"
                dir="ltr"
              />
            </label>
            <label className="field">
              <span className="field-label">{t("seriesEpisodeTitle")}</span>
              <input dir="auto" value={episode.title} maxLength={100} onChange={(e) => setEpisode({ ...episode, title: e.target.value })} data-testid="episode-title" />
            </label>
            <p className="panel-note">{t("seriesEpisodeNote")}</p>
            <div className="modal-row">
              <button className="ghost" onClick={() => setEpisode(null)}>
                {t("back")}
              </button>
              <button className="primary" onClick={make} disabled={busy} data-testid="episode-make">
                {t("seriesMakeEpisode")}
              </button>
            </div>
          </>
        ) : editing ? (
          <SeriesForm series={editing} onSave={save} onDelete={remove} onCancel={() => setEditing(null)} onError={onError} />
        ) : (
          <>
            <div className="modal-title">{t("seriesTitle")}</div>
            <p className="panel-note">{t("seriesIntro")}</p>
            <div className="series-list">
              {list?.map((s) => (
                <div key={s.id} className="series-row" data-testid="series-row">
                  <span className="series-name" dir="auto">
                    {s.name}
                    <span className="project-meta">{t("seriesNext", { title: episodeTitle(s.next, s.lang) })}</span>
                  </span>
                  <button className="ghost" onClick={() => setEditing(s)} data-testid="series-edit">
                    {t("edit")}
                  </button>
                  <button className="primary" onClick={() => startEpisode(s)} data-testid="series-new-episode">
                    {t("seriesNewEpisode")}
                  </button>
                </div>
              ))}
              {list?.length === 0 && <p className="home-empty">{t("seriesNone")}</p>}
            </div>
            <div className="modal-row">
              <button className="ghost" onClick={p.onClose} data-testid="series-close">
                {t("close")}
              </button>
              <button className={list?.length ? "soft" : "primary"} onClick={() => setEditing(blankSeries(lang))} data-testid="series-add">
                {t("seriesAdd")}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

const FORMATS: { id: VideoFormat; label: Key }[] = [
  { id: "vertical", label: "vertical" },
  { id: "landscape", label: "landscape" },
  { id: "square", label: "square" },
];

function SeriesForm(p: { series: Series; onSave: (s: Series) => void; onDelete: (s: Series) => void; onCancel: () => void; onError: (e: unknown) => void }) {
  const t = useT();
  const { lang } = useLang();
  const [s, setS] = useState<Series>(p.series);
  const [asking, setAsking] = useState(false);
  const [cards, setCards] = useState<LibraryItem[]>([]);
  const { onError } = p;
  useEffect(() => {
    api.library().then((l) => setCards(l.items.filter((i) => i.kind === "intro" || i.kind === "outro")), onError);
  }, [onError]);
  const set = (patch: Partial<Series>) => setS((x) => ({ ...x, ...patch }));
  const lookId = s.look?.preset ?? (s.look ? "custom" : "original");
  const captionsId = TEMPLATES.find((tpl) => JSON.stringify(tpl.captions) === JSON.stringify(s.captions))?.id ?? (s.captions ? "custom" : "default");

  return (
    <>
      <div className="modal-title">{p.series.id ? t("seriesEdit") : t("seriesAdd")}</div>
      <label className="field">
        <span className="field-label">{t("seriesName")}</span>
        <input dir="auto" value={s.name} onChange={(e) => set({ name: e.target.value })} placeholder={t("seriesNameHint")} data-testid="series-name" autoFocus />
      </label>
      <div className="field-label">{t("seriesShape")}</div>
      <div className="chips">
        {FORMATS.map((f) => (
          <button key={f.id} className={s.format === f.id ? "chip on" : "chip"} aria-pressed={s.format === f.id} onClick={() => set({ format: f.id })} data-format={f.id}>
            {t(f.label)}
          </button>
        ))}
      </div>
      <PartPicker which="intro" part={s.intro} cards={cards.filter((c) => c.kind === "intro")} onPart={(intro) => set({ intro })} />
      <PartPicker which="outro" part={s.outro} cards={cards.filter((c) => c.kind === "outro")} onPart={(outro) => set({ outro })} />
      <MoreOptions id="series" hint="seriesMoreHint">
        <div className="field-label">{t("look")}</div>
        <div className="chips">
          {PRESETS.filter((x) => x.id !== "auto").map((x) => (
            <button
              key={x.id}
              className={lookId === x.id ? "chip on" : "chip"}
              aria-pressed={lookId === x.id}
              onClick={() => set({ look: x.look ? { ...x.look, grain: s.look?.grain, vignette: s.look?.vignette, letterbox: s.look?.letterbox } : null })}
              data-series-look={x.id}
            >
              {t(`look_${x.id}` as Key)}
            </button>
          ))}
        </div>
        <div className="field-label">{t("seriesCaptions")}</div>
        <div className="chips">
          <button className={captionsId === "default" ? "chip on" : "chip"} onClick={() => set({ captions: null })} data-series-captions="default">
            {t("seriesCaptionsDefault")}
          </button>
          {TEMPLATES.map((tpl) => (
            <button key={tpl.id} className={captionsId === tpl.id ? "chip on" : "chip"} onClick={() => set({ captions: tpl.captions })} data-series-captions={tpl.id}>
              {t(tpl.title)}
            </button>
          ))}
        </div>
        <div className="field-label">{t("seriesLang")}</div>
        <div className="chips">
          {(["en", "ar"] as const).map((l) => (
            <button key={l} className={s.lang === l ? "chip on" : "chip"} onClick={() => set({ lang: l })} data-series-lang={l}>
              {episodeTitle(s.next, l)}
            </button>
          ))}
        </div>
        <label className="field">
          <span className="field-label">{t("seriesNextNumber")}</span>
          <input type="number" min={1} value={s.next} onChange={(e) => set({ next: episodeNumber(e.target.value) })} data-testid="series-next" dir="ltr" />
        </label>
      </MoreOptions>
      {asking && (
        <p className="panel-note warn" role="alert" data-testid="series-delete-ask">
          {t("seriesDeleteAsk", { name: p.series.name })}
        </p>
      )}
      <div className="modal-row">
        {p.series.id && !asking && (
          <button className="ghost danger" onClick={() => setAsking(true)} data-testid="series-delete">
            {t("delete")}
          </button>
        )}
        {asking && (
          <>
            <button className="ghost" onClick={() => setAsking(false)} data-testid="series-delete-keep">
              {t("seriesDeleteKeep")}
            </button>
            <button className="primary danger" onClick={() => p.onDelete(p.series)} data-testid="series-delete-yes">
              {t("seriesDeleteYes")}
            </button>
          </>
        )}
        <button className="ghost" onClick={p.onCancel}>
          {t("cancel")}
        </button>
        <button className="primary" onClick={() => p.onSave({ ...s, lang: s.lang || lang })} disabled={!s.name.trim()} data-testid="series-save">
          {t("seriesSave")}
        </button>
      </div>
    </>
  );
}

/** Chooses an opening or ending: nothing, a library card or your own clip. */
function PartPicker(p: { which: "intro" | "outro"; part: SeriesPart | null; cards: LibraryItem[]; onPart: (x: SeriesPart | null) => void }) {
  const t = useT();
  const { lang } = useLang();
  const file = partFile(p.part);
  async function pick() {
    const hook = (window as { __qassaPickFile?: () => string }).__qassaPickFile;
    const picked = hook
      ? hook()
      : await open({ multiple: false, filters: [{ name: t("seriesClipFiles"), extensions: ["mp4", "mov", "m4v", "webm", "mkv", "png", "jpg", "jpeg"] }] });
    if (typeof picked === "string") p.onPart({ kind: "file", path: picked });
  }
  return (
    <>
      <div className="field-label">{t(p.which === "intro" ? "seriesIntroPart" : "seriesOutroPart")}</div>
      <div className="chips" data-testid={`series-${p.which}`}>
        <button className={!p.part ? "chip on" : "chip"} onClick={() => p.onPart(null)} data-part="none">
          {t("seriesNoPart")}
        </button>
        {p.cards.map((c) => {
          const on = p.part?.kind === "card" && p.part.item === c.id;
          return (
            <button key={c.id} className={on ? "chip on" : "chip"} aria-pressed={on} onClick={() => p.onPart({ kind: "card", item: c.id })} data-part={c.id}>
              {cardLabel(c.name[lang] || c.name.en)}
            </button>
          );
        })}
        <button className={file ? "chip on" : "chip"} onClick={pick} data-part="file" title={file ?? undefined}>
          {file ? t("seriesYourClipNamed", { name: file }) : t("seriesYourClip")}
        </button>
      </div>
    </>
  );
}
