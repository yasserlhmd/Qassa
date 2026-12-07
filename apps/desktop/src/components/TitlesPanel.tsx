import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { clock } from "../shortsMath";
import { TITLE_LOOKS, TITLE_MOTIONS, TITLE_SECONDS, newTitle } from "../titlesMath";
import type { Brand, Command, Snapshot, Time, Title, TitleLook, TitleMotion } from "../types";
import { DEFAULT_BRAND, TICKS_PER_SECOND, timelineEnd } from "../types";
import { BrandForm } from "./BrandForm";
import { BrandProfiles } from "./BrandProfiles";
import { MoreOptions } from "./MoreOptions";
import { FontPicker } from "./FontPicker";
import { projectIsArabic } from "../fontMath";
import { looksArabic as looksArabicText } from "../speakMath";
import { TitleIcon } from "./Icons";
import { StickerPicker } from "./Stickers";

interface Props {
  snap: Snapshot;
  playhead: Time;
  onSnap: (s: Snapshot) => void;
  onRun: (c: Command) => void;
  onSeek: (t: Time) => void;
  onError: (e: unknown) => void;
  onClose: () => void;
  onPickSticker: (id: string) => void;
  /** Waits for a click on the picture, then pins the title there. */
  onPinPick?: (id: string) => void;
}

/** Side panel: words on the video for a few seconds, and the brand kit. */
export function TitlesPanel(p: Props) {
  const t = useT();
  const tl = p.snap.timeline;
  const titles = tl.titles ?? [];
  const end = timelineEnd(tl);
  const [text, setText] = useState("");
  const [look, setLook] = useState<TitleLook>("hook");
  const [motion, setMotion] = useState<TitleMotion>("pop");
  const [secs, setSecs] = useState(3);
  const [kit, setKit] = useState<Brand | null>(null);
  const { onError, onSnap } = p;

  useEffect(() => {
    api.getBrand().then(setKit, onError);
  }, [onError]);

  function add() {
    if (!text.trim()) return;
    const id = `title-${Date.now().toString(36)}`;
    p.onRun({ command: "addTitle", title: newTitle(id, text, p.playhead, look, secs, end, motion) });
    setText("");
  }

  // The video's own brand; without one, the saved kit, not yet shown.
  const brand: Brand = tl.brand ?? { ...(kit ?? DEFAULT_BRAND), show: false };
  async function saveBrand(change: Brand) {
    // Setting up the brand on a video without one shows it there, unless
    // the change was the show switch itself.
    const b = !tl.brand && change.show === brand.show ? { ...change, show: true } : change;
    try {
      onSnap(await api.saveBrand(b, true));
      setKit({ ...b, show: true });
    } catch (e) {
      onError(e);
    }
  }

  return (
    <aside className="side-panel" data-testid="titles-panel" aria-label={t("titles")}>
      <div className="panel-head">
        <span className="panel-title icon-text">
          <TitleIcon />
          {t("titlesAndStickers")}
        </span>
        <button className="ghost icon-only" onClick={p.onClose} title={t("close")}>
          ✕
        </button>
      </div>
      <div className="panel-body">
        <textarea
          className="text-input title-write"
          dir="auto"
          rows={2}
          maxLength={200}
          placeholder={t("titleWrite")}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              add();
            }
          }}
          data-testid="title-text"
        />
        <div className="chips">
          {TITLE_LOOKS.map((l) => (
            <button key={l.look} className={`chip title-look-${l.look}${look === l.look ? " on" : ""}`} onClick={() => setLook(l.look)} data-title-look={l.look}>
              {t(l.label)}
            </button>
          ))}
        </div>
        <button className="primary title-add" onClick={add} disabled={!text.trim()} data-testid="title-add">
          {t("titleAddAt", { t: clock(p.playhead) })}
        </button>
        <MoreOptions id="titles" hint="titlesMoreHint">
          <div className="field-label">{t("titleComesIn")}</div>
          <div className="chips">
            {TITLE_MOTIONS.map((m) => (
              <button key={m.motion} className={motion === m.motion ? "chip on" : "chip"} onClick={() => setMotion(m.motion)} data-title-motion={m.motion}>
                {t(m.label)}
              </button>
            ))}
          </div>
          <FontPicker
            font={tl.captions.font}
            arabic={projectIsArabic(tl) || looksArabicText(text)}
            onPick={(font) => p.onRun({ command: "setCaptionStyle", style: { ...tl.captions, font } })}
            onError={onError}
          />
          <div>
            <div className="field-label">{t("titleFor")}</div>
            <div className="chips" dir="ltr">
              {TITLE_SECONDS.map((s) => (
                <button key={s} className={secs === s ? "chip on" : "chip"} onClick={() => setSecs(s)}>
                  {s} {t("secondsShort")}
                </button>
              ))}
            </div>
          </div>
        </MoreOptions>

        <div className="field-label">{t("titleOnVideo")}</div>
        {titles.length === 0 ? (
          <p className="panel-note">{t("titleNone")}</p>
        ) : (
          <ol className="title-list" data-testid="title-list">
            {titles.map((x) => (
              <TitleRow
                key={`${x.id}:${x.text}:${x.look}:${x.motion ?? "fade"}:${x.pin ? "pin" : ""}`}
                title={x}
                now={p.playhead >= x.start && p.playhead < x.start + x.duration}
                onRun={p.onRun}
                onSeek={p.onSeek}
                onPin={async (how) => {
                  try {
                    if (how === "still") p.onRun({ command: "pin", id: x.id, pin: null });
                    else if (how === "pick") p.onPinPick?.(x.id);
                    else onSnap(await api.pinTo(x.id, null, how === "face"));
                  } catch (e) {
                    onError(e);
                  }
                }}
              />
            ))}
          </ol>
        )}

        <StickerPicker timeline={tl} playhead={p.playhead} onRun={p.onRun} onPick={p.onPickSticker} />

        <MoreOptions id="brand" label="brandAndBar" hint="brandAndBarHint">
          <div className="panel-section">
            <div className="field-label strong">{t("yourBrand")}</div>
            <p className="panel-note">{t("brandIntro")}</p>
            <BrandProfiles
              brand={brand}
              apply
              onBrand={(b, snap) => {
                onSnap(snap);
                setKit({ ...b, show: true });
              }}
              onError={onError}
            />
            <BrandForm brand={brand} onChange={saveBrand} showToggle />
          </div>
          <div className="panel-section">
            <label className="switch" title={t("progressHint")}>
              <input
                type="checkbox"
                checked={!!tl.progress}
                onChange={(e) => p.onRun({ command: "setProgressBar", bar: e.target.checked ? { place: tl.progress?.place ?? "bottom" } : null })}
                data-testid="progress-bar"
              />
              <span>{t("progressBar")}</span>
            </label>
            {tl.progress && (
              <div className="chips">
                {(["top", "bottom"] as const).map((place) => (
                  <button key={place} className={tl.progress?.place === place ? "chip on" : "chip"} onClick={() => p.onRun({ command: "setProgressBar", bar: { place } })} data-progress-place={place}>
                    {t(place === "top" ? "progressTop" : "progressBottom")}
                  </button>
                ))}
              </div>
            )}
            <p className="panel-note">{t("progressNote")}</p>
          </div>

        </MoreOptions>
      </div>
    </aside>
  );
}

type PinHow = "still" | "moving" | "face" | "pick";

function TitleRow(p: { title: Title; now: boolean; onRun: (c: Command) => void; onSeek: (t: Time) => void; onPin: (how: PinHow) => Promise<void> }) {
  const t = useT();
  const x = p.title;
  const [pinning, setPinning] = useState(false);
  const done = useRef(false);
  const commit = (text: string) => {
    if (done.current || !text.trim() || text.trim() === x.text) return;
    done.current = true;
    p.onRun({ command: "editTitle", title: { ...x, text: text.trim() } });
  };
  return (
    <li className={p.now ? "title-item now" : "title-item"} data-testid="title-item">
      <button className="ghost line-time" onClick={() => p.onSeek(x.start)}>
        <bdi dir="ltr">
          {clock(x.start)} · {Math.round((x.duration / TICKS_PER_SECOND) * 10) / 10} {t("secondsShort")}
        </bdi>
      </button>
      <input
        className="line-text"
        dir="auto"
        defaultValue={x.text}
        onFocus={() => p.onSeek(x.start)}
        onBlur={(e) => commit(e.target.value)}
        onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      />
      <span className="title-item-looks">
        {TITLE_LOOKS.map((l) => (
          <button
            key={l.look}
            className={x.look === l.look ? "chip mini on" : "chip mini"}
            onClick={() => x.look !== l.look && p.onRun({ command: "editTitle", title: { ...x, look: l.look } })}
          >
            {t(l.label)}
          </button>
        ))}
        <select
          className="mini-select"
          value={x.motion ?? "fade"}
          onChange={(e) => p.onRun({ command: "editTitle", title: { ...x, motion: e.target.value as TitleMotion } })}
          aria-label={t("titleComesIn")}
          data-row-motion
        >
          {TITLE_MOTIONS.map((m) => (
            <option key={m.motion} value={m.motion}>
              {t(m.label)}
            </option>
          ))}
        </select>
        <select
          className="mini-select"
          value={pinning ? "busy" : x.pin ? "pinned" : "still"}
          disabled={pinning}
          onChange={async (e) => {
            const how = e.target.value as PinHow;
            setPinning(true);
            try {
              await p.onPin(how);
            } finally {
              setPinning(false);
            }
          }}
          aria-label={t("pinTitle")}
          title={t("pinHint")}
          data-row-pin
        >
          {pinning && <option value="busy">{t("pinWorking")}</option>}
          {x.pin && <option value="pinned">{t("pinPinned")}</option>}
          <option value="still">{t("pinStill")}</option>
          <option value="moving">{t("pinMoving")}</option>
          <option value="face">{t("pinFace")}</option>
          <option value="pick">{t("pinPick")}</option>
        </select>
        <button
          className="ghost icon-only"
          onClick={() => p.onRun({ command: "removeTitle", id: x.id })}
          title={t("titleRemove")}
          aria-label={t("titleRemove")}
          data-testid="title-remove"
        >
          ✕
        </button>
      </span>
    </li>
  );
}
