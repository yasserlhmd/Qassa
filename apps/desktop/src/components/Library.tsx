import { AnimateChips } from "./AnimateChips";
import { MoreOptions } from "./MoreOptions";
import { useEffect, useMemo, useRef, useState } from "react";
import { api } from "../api";
import { useLang, useT, type Key } from "../i18n";
import type { Lang } from "../i18n";
import {
  LIBRARY_KINDS,
  MAX_SECONDS,
  MAX_SIZE,
  MIN_SECONDS,
  MIN_SIZE,
  POSITIONS,
  type ShownKind,
  clampSeconds,
  clampSize,
  defaultTexts,
  isShown,
  isSvg,
  licenceName,
  madeForQassa,
  newOverlay,
  noCredit,
  overlaysAt,
  posOf,
  quickWords,
} from "../libraryMath";
import { search } from "../librarySearch";
import { clock } from "../shortsMath";
import type { Command, Library, LibraryItem, Overlay, Snapshot, Time } from "../types";
import { TICKS_PER_SECOND, timelineEnd } from "../types";
import { FilmIcon, LibraryIcon } from "./Icons";

const KIND_NAMES: Record<ShownKind, Key> = {
  "text-holder": "libKind_text_holder",
  card: "libKind_card",
  cta: "libKind_cta",
  shape: "libKind_shape",
  sticker: "libKind_sticker",
  intro: "libKind_intro",
  outro: "libKind_outro",
  sound: "libKind_sound",
};

// The library and its pictures do not change while the app runs.
let libraryLoad: Promise<Library> | null = null;
function loadLibrary(): Promise<Library> {
  if (!libraryLoad) {
    libraryLoad = api.library();
    libraryLoad.catch(() => (libraryLoad = null));
  }
  return libraryLoad;
}
const svgs = new Map<string, string>();
const svgLoads = new Map<string, Promise<string>>();
function loadSvg(file: string): Promise<string> {
  let load = svgLoads.get(file);
  if (!load) {
    load = api.libraryFile(file).then((s) => {
      svgs.set(file, s);
      return s;
    });
    load.catch(() => svgLoads.delete(file));
    svgLoads.set(file, load);
  }
  return load;
}

const WITH_SOUND = "qassa.libraryWithSound";
function readWithSound(): boolean {
  try {
    return localStorage.getItem(WITH_SOUND) !== "0";
  } catch {
    return true;
  }
}
function saveWithSound(on: boolean) {
  try {
    localStorage.setItem(WITH_SOUND, on ? "1" : "0");
  } catch {
    /* storage unavailable */
  }
}

const nameOf = (item: LibraryItem, lang: Lang) => item.name[lang] || item.name.en;

interface Props {
  snap: Snapshot;
  playhead: Time;
  onRun: (c: Command) => Promise<void>;
  onSnap: (s: Snapshot) => void;
  onError: (e: unknown) => void;
  onClose: () => void;
}

/** Side panel: ready-made shapes, text boxes, cards, buttons, stickers,
 * openings, endings and sounds, put on the video at the playhead. */
export function LibraryPanel(p: Props) {
  const t = useT();
  const { lang } = useLang();
  const tl = p.snap.timeline;
  const [lib, setLib] = useState<Library | null>(null);
  const [kind, setKind] = useState<ShownKind>("text-holder");
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<string | null>(null);
  const [withSound, setWithSound] = useState(readWithSound);
  const [playing, setPlaying] = useState<string | null>(null);
  const audio = useRef<{ a: HTMLAudioElement; url: string } | null>(null);
  const listenAsk = useRef(0);
  /** Stops the sound being listened to and lets go of its data. */
  const stopListening = () => {
    const now = audio.current;
    audio.current = null;
    if (now) {
      now.a.pause();
      URL.revokeObjectURL(now.url);
    }
  };
  const { onError } = p;

  useEffect(() => {
    let live = true;
    loadLibrary().then((l) => live && setLib(l), onError);
    return () => {
      live = false;
    };
  }, [onError]);
  useEffect(
    () => () => {
      listenAsk.current++;
      const now = audio.current;
      now?.a.pause();
      if (now) URL.revokeObjectURL(now.url);
    },
    [],
  );

  const shown = useMemo(() => (lib?.items ?? []).filter((i) => isShown(i.kind)), [lib]);
  const list = useMemo(() => (query.trim() ? search(shown, query) : shown.filter((i) => i.kind === kind)), [shown, query, kind]);
  const pictures = list.filter((i) => i.kind !== "sound");
  const sounds = list.filter((i) => i.kind === "sound");
  const byId = useMemo(() => new Map((lib?.items ?? []).map((i) => [i.id, i])), [lib]);

  const overlays = tl.overlays ?? [];
  const here = overlaysAt(overlays, p.playhead);
  const current = overlays.find((o) => o.id === picked) ?? null;

  async function listen(item: LibraryItem) {
    stopListening();
    const ask = ++listenAsk.current;
    if (playing === item.id || !lib) {
      setPlaying(null);
      return;
    }
    setPlaying(item.id);
    try {
      const bytes = await api.librarySound(item.file);
      // Another sound was clicked while this one loaded.
      if (ask !== listenAsk.current) return;
      const url = URL.createObjectURL(new Blob([bytes], { type: "audio/ogg" }));
      const a = new Audio(url);
      a.onended = () => {
        stopListening();
        setPlaying((k) => (k === item.id ? null : k));
      };
      audio.current = { a, url };
      await a.play();
    } catch (e) {
      setPlaying((k) => (k === item.id ? null : k));
      onError(e);
    }
  }

  async function addSound(item: LibraryItem, at: Time) {
    try {
      p.onSnap(await api.addLibrarySound(item.file, at));
    } catch (e) {
      onError(e);
    }
  }

  async function add(item: LibraryItem) {
    const id = `overlay-${Date.now().toString(36)}`;
    const overlay = newOverlay(id, item, lang, p.playhead, timelineEnd(tl));
    setPicked(id);
    // The card's sound only goes on when the card did.
    try {
      p.onSnap(await api.execute({ command: "addOverlay", overlay }));
    } catch (e) {
      onError(e);
      return;
    }
    const sound = item.sound ? byId.get(item.sound) : undefined;
    if (withSound && (item.kind === "card" || item.kind === "cta") && sound?.kind === "sound") await addSound(sound, overlay.start);
  }

  return (
    <aside className="side-panel" data-testid="library-panel" aria-label={t("library")}>
      <div className="panel-head">
        <span className="panel-title icon-text">
          <LibraryIcon />
          {t("library")}
        </span>
        <button className="ghost icon-only" onClick={p.onClose} title={t("close")}>
          ✕
        </button>
      </div>
      <div className="panel-body">
        <p className="panel-note">{t("libIntro")}</p>
        <input
          className="text-input"
          type="search"
          dir="auto"
          placeholder={t("libSearch")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          aria-label={t("libSearch")}
          data-testid="library-search"
        />
        <div className="chips" role="tablist">
          {LIBRARY_KINDS.map((k) => (
            <button
              key={k}
              role="tab"
              className={kind === k && !query.trim() ? "chip on" : "chip"}
              aria-selected={kind === k && !query.trim()}
              onClick={() => {
                setKind(k);
                setQuery("");
              }}
              data-kind={k}
            >
              {t(KIND_NAMES[k])}
            </button>
          ))}
        </div>

        {!lib ? (
          <p className="panel-note">{t("libLoading")}</p>
        ) : list.length === 0 ? (
          <p className="panel-note">{t("libNothing")}</p>
        ) : (
          <>
            {pictures.length > 0 && (
              <div className="lib-grid">
                {pictures.map((item) => (
                  <button
                    key={item.id}
                    className={`lib-tile lib-${item.kind}`}
                    onClick={() => add(item)}
                    title={`${nameOf(item, lang)} · ${t("libAddAt", { t: clock(p.playhead) })}`}
                    data-item={item.id}
                  >
                    {isSvg(item) ? (
                      <SvgPreview file={item.file} />
                    ) : (
                      <span className="lib-template">
                        <FilmIcon size={26} />
                      </span>
                    )}
                    <span className="lib-tile-name">{nameOf(item, lang)}</span>
                  </button>
                ))}
              </div>
            )}
            {sounds.length > 0 && (
              <div className="lib-sounds">
                {sounds.map((item) => {
                  const on = playing === item.id;
                  return (
                    <div key={item.id} className="lib-sound" data-item={item.id}>
                      <button
                        className={on ? "mood-play playing" : "mood-play"}
                        onClick={() => listen(item)}
                        title={on ? t("libStop") : t("libListen")}
                        aria-label={on ? t("libStop") : t("libListen")}
                        data-play
                      >
                        {on ? "■" : "▶"}
                      </button>
                      <span className="lib-sound-name">{nameOf(item, lang)}</span>
                      <button className="sfx-add lib-sound-add" onClick={() => addSound(item, p.playhead)} title={t("libAddAt", { t: clock(p.playhead) })} data-add>
                        {t("libAdd")} <span className="muted">+</span>
                      </button>
                    </div>
                  );
                })}
              </div>
            )}
          </>
        )}

        <label className="switch" title={t("libWithSoundHint")}>
          <input
            type="checkbox"
            checked={withSound}
            onChange={(e) => {
              setWithSound(e.target.checked);
              saveWithSound(e.target.checked);
            }}
            data-testid="library-with-sound"
          />
          <span>{t("libWithSound")}</span>
        </label>

        {here.length > 0 && (
          <div className="panel-section">
            <div className="field-label strong">{t("libOnVideo")}</div>
            <div className="chips">
              {here.map((o) => {
                const item = byId.get(o.item);
                return (
                  <button key={o.id} className={o.id === picked ? "chip on" : "chip"} onClick={() => setPicked(o.id)} data-overlay={o.id}>
                    {item ? nameOf(item, lang) : o.item}
                  </button>
                );
              })}
            </div>
            {!current && <p className="panel-note">{t("libPickOne")}</p>}
          </div>
        )}

        {current && (
          <OverlayEdit
            key={current.id}
            overlay={current}
            item={byId.get(current.item)}
            lang={lang}
            onRun={p.onRun}
            onRemoved={() => setPicked(null)}
          />
        )}
      </div>
    </aside>
  );
}

function SvgPreview({ file }: { file: string }) {
  const [svg, setSvg] = useState<string | null>(() => svgs.get(file) ?? null);
  useEffect(() => {
    if (svg) return;
    let live = true;
    loadSvg(file).then(
      (s) => live && setSvg(s),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [file, svg]);
  return svg ? <img src={"data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg)} alt="" draggable={false} /> : <span className="lib-template" />;
}

/** Changing the item picked on the video: its words, size, place and length. */
function OverlayEdit(p: { overlay: Overlay; item: LibraryItem | undefined; lang: Lang; onRun: (c: Command) => Promise<void>; onRemoved: () => void }) {
  const t = useT();
  const o = p.overlay;
  const item = p.item;
  const edit = (change: Partial<Overlay>) => p.onRun({ command: "editOverlay", overlay: { ...o, ...change } });
  const defaults = item ? defaultTexts(item, p.lang) : {};
  const fields = item?.fields ?? [];
  const texts = { ...defaults, ...(o.texts ?? {}) };
  const setText = (id: string, text: string) => {
    if (text === texts[id]) return;
    edit({ texts: { ...texts, [id]: text } });
  };
  const quick = item?.pattern && fields.some((f) => f.id === "text") ? quickWords(item.pattern, p.lang) : [];
  const secs = o.duration / TICKS_PER_SECOND;

  return (
    <div className="panel-section lib-edit" data-testid="overlay-edit">
      <div className="field-label strong">{item ? nameOf(item, p.lang) : o.item}</div>
      {fields.map((f) => (
        <label key={f.id} className="lib-field">
          <span className="field-label">{f.label[p.lang] || f.label.en}</span>
          <FieldInput value={texts[f.id] ?? ""} maxLength={f.maxChars} id={f.id} onCommit={(v) => setText(f.id, v)} />
        </label>
      ))}
      {quick.length > 0 && (
        <>
          <div className="field-label">{t("libQuick")}</div>
          <div className="chips">
            {quick.map((q) => (
              <button key={q} className={texts.text === q ? "chip mini on" : "chip mini"} onClick={() => setText("text", q)} data-quick={q}>
                {q}
              </button>
            ))}
          </div>
        </>
      )}
      {!o.full && (
        <>
          <div className="field-label">{t("libPlace")}</div>
          <div className="chips">
            {POSITIONS.map((pos) => (
              <button key={pos.pos} className={posOf(o.y) === pos.pos ? "chip on" : "chip"} onClick={() => o.y !== pos.y && edit({ y: pos.y })} data-pos={pos.pos}>
                {t(`libPos_${pos.pos}` as Key)}
              </button>
            ))}
          </div>
        </>
      )}
      <MoreOptions id="overlay" hint="overlayMoreHint">
        {!o.full && (
          <>
            <div className="field-label">{t("libSize")}</div>
            <CommitSlider
              value={o.size}
              min={MIN_SIZE}
              max={MAX_SIZE}
              step={0.01}
              label={t("libSize")}
              show={(v) => `${Math.round(v * 100)}%`}
              onCommit={(v) => edit({ size: clampSize(v) })}
              testId="overlay-size"
            />
          </>
        )}
        {!o.full && !o.file.endsWith(".json") && (
          <>
            <div className="field-label">{t("animate")}</div>
            <AnimateChips value={o.animate} onPick={(animate) => edit({ animate })} testId="overlay-animate" />
          </>
        )}
        <div className="field-label">{t("libDuration")}</div>
        <CommitSlider
          value={secs}
          min={MIN_SECONDS}
          max={Math.max(MAX_SECONDS, secs)}
          step={0.5}
          label={t("libDuration")}
          show={(v) => `${Math.round(v * 10) / 10} ${t("secondsShort")}`}
          onCommit={(v) => edit({ duration: Math.round(clampSeconds(v) * TICKS_PER_SECOND) })}
          testId="overlay-duration"
        />
      </MoreOptions>
      {item && (
        <p className="panel-note" data-testid="overlay-licence">
          {t(noCredit(item.licence) ? "libFree" : "libFreeCredit", { licence: licenceName(item.licence) })} ·{" "}
          {madeForQassa(item) ? t("libMadeForQassa") : t("libBy", { author: item.author })}
          {item.attribution && (
            <>
              <br />
              <bdi>{item.attribution}</bdi>
            </>
          )}
        </p>
      )}
      <button
        className="ghost"
        onClick={() => {
          p.onRun({ command: "removeOverlay", id: o.id });
          p.onRemoved();
        }}
        data-testid="overlay-remove"
      >
        {t("libRemove")}
      </button>
    </div>
  );
}

/** A text box that sends its words when it loses focus or Enter is pressed:
 * one change, one undo step. */
function FieldInput(p: { id: string; value: string; maxLength?: number; onCommit: (v: string) => void }) {
  const [draft, setDraft] = useState(p.value);
  const [was, setWas] = useState(p.value);
  // Undo or a quick pick changes the words from outside.
  if (was !== p.value) {
    setWas(p.value);
    setDraft(p.value);
  }
  return (
    <input
      className="text-input"
      dir="auto"
      value={draft}
      maxLength={p.maxLength}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => draft !== p.value && p.onCommit(draft)}
      onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      data-field={p.id}
    />
  );
}

/** A slider that moves freely and sends its value when let go. */
function CommitSlider(p: { value: number; min: number; max: number; step: number; label: string; show: (v: number) => string; onCommit: (v: number) => void; testId: string }) {
  const [draft, setDraft] = useState(p.value);
  const [was, setWas] = useState(p.value);
  if (was !== p.value) {
    setWas(p.value);
    setDraft(p.value);
  }
  // Letting go and leaving the slider both send; the same value goes once.
  // What was sent, from which value: after an undo the same number can go again.
  const sent = useRef<{ value: number; from: number } | null>(null);
  const commit = () => {
    if (draft === p.value || (sent.current?.value === draft && sent.current.from === p.value)) return;
    sent.current = { value: draft, from: p.value };
    p.onCommit(draft);
  };
  return (
    <div className="lib-slider">
      <input
        type="range"
        dir="ltr"
        min={p.min}
        max={p.max}
        step={p.step}
        value={draft}
        aria-label={p.label}
        onChange={(e) => setDraft(Number(e.target.value))}
        onPointerUp={commit}
        onKeyUp={commit}
        onBlur={commit}
        data-testid={p.testId}
      />
      <span className="volume-value" dir="ltr">
        {p.show(draft)}
      </span>
    </div>
  );
}
