import { useEffect, useRef, useState } from "react";
import { api, type Cleanup, type Span, type TextWord } from "../api";
import { useT } from "../i18n";
import {
  selected,
  shortSeconds,
  textItems,
  wordAt,
  type Selection,
} from "../textMath";
import type { Snapshot, Time } from "../types";
import { TextIcon } from "./Icons";
import { ListenBox } from "./Listen";
import { StoryOutline } from "./Outline";
import { FixWord } from "./YourVoice";
import { fixable } from "../voiceMath";

interface Props {
  snap: Snapshot;
  playhead: Time;
  onSnap: (s: Snapshot) => void;
  onSeek: (t: Time) => void;
  onError: (e: unknown) => void;
  onClose: () => void;
  /** A clean-up or cut happened: show what it did, with Undo. */
  onCleaned?: (
    kind: CleanKind,
    n: number,
    after: Snapshot,
    title?: string,
  ) => void;
  /** Show (or hide, with null) on the timeline what a button would cut. */
  onMarks?: (marks: Span[] | null) => void;
}

export type CleanKind = "takes" | "pauses" | "fillers" | "words" | "moved";

/** Side panel: the video as text. Click a word to go there, select words and
 * delete them to cut them out, or clean up pauses and filler words at once. */
export function TextPanel(p: Props) {
  const t = useT();
  const tl = p.snap.timeline;
  const has = Object.keys(tl.transcripts ?? {}).length > 0;
  const [words, setWords] = useState<TextWord[]>([]);
  const [cleanup, setCleanup] = useState<Cleanup | null>(null);
  const [sel, setSel] = useState<Selection | null>(null);
  const [busy, setBusy] = useState(false);
  const [view, setView] = useState<"words" | "story">("words");
  // "Fix one word" open for the selection.
  const [fixing, setFixing] = useState(false);
  const { onSnap, onError } = p;
  const doc = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setSel(null);
    setFixing(false);
    if (!has) {
      setWords([]);
      setCleanup(null);
      return;
    }
    api.transcriptWords().then(setWords, onError);
    api.cleanupSummary().then(setCleanup, onError);
  }, [has, p.snap.revision, onError]);

  async function act(run: () => Promise<Snapshot>, kind: CleanKind, n: number) {
    if (busy) return;
    setBusy(true);
    p.onMarks?.(null);
    try {
      const after = await run();
      if (p.onCleaned) p.onCleaned(kind, n, after);
      else onSnap(after);
    } catch (e) {
      onError(e);
    } finally {
      setBusy(false);
    }
  }

  const range = selected(sel);
  const fixTarget = fixable(words, range);
  function cutSelection() {
    if (!range) return;
    const picked = words
      .slice(range[0], range[1] + 1)
      .map((w): [string, number] => [w.asset, w.index]);
    act(() => api.cutWords(picked), "words", picked.length);
  }

  function pick(i: number, extend: boolean) {
    setSel((s) =>
      extend && s ? { anchor: s.anchor, focus: i } : { anchor: i, focus: i },
    );
    setFixing(false);
    if (!extend) p.onSeek(words[i].start);
    doc.current?.focus();
  }

  function onKey(e: React.KeyboardEvent) {
    if ((e.key === "Delete" || e.key === "Backspace") && range) cutSelection();
    else if (e.key === "Escape") setSel(null);
    else return;
    // Keep the editor's own Delete (remove clip) from also running.
    e.preventDefault();
    e.stopPropagation();
  }

  const now = wordAt(words, p.playhead);
  const playing = now >= 0 && p.playhead < words[now].end ? now : -1;

  return (
    <aside
      className="side-panel"
      data-testid="text-panel"
      aria-label={t("text")}
    >
      <div className="panel-head">
        <span className="panel-title icon-text">
          <TextIcon />
          {t("text")}
        </span>
        <button
          className="ghost icon-only"
          onClick={p.onClose}
          title={t("close")}
        >
          ✕
        </button>
      </div>

      {!has ? (
        <ListenBox
          intro="textIntro"
          button="writeWords"
          testId="write-words"
          note="captionsComeToo"
          onSnap={onSnap}
          onError={onError}
        />
      ) : (
        <div className="panel-body">
          <div className="tabs" role="tablist">
            <button
              role="tab"
              aria-selected={view === "words"}
              className={view === "words" ? "tab on" : "tab"}
              onClick={() => setView("words")}
              data-testid="tab-words"
            >
              {t("tabWords")}
            </button>
            <button
              role="tab"
              aria-selected={view === "story"}
              className={view === "story" ? "tab on" : "tab"}
              onClick={() => setView("story")}
              data-testid="tab-story"
            >
              {t("tabStory")}
            </button>
          </div>
          {view === "story" ? (
            <StoryOutline
              snap={p.snap}
              playhead={p.playhead}
              onSeek={p.onSeek}
              onError={onError}
              onMoved={(title, after) =>
                p.onCleaned
                  ? p.onCleaned("moved", 0, after, title)
                  : onSnap(after)
              }
            />
          ) : (
            <>
              <div className="field-label">{t("cleanUp")}</div>
              <div className="cleanup">
                <CleanupButton
                  label={t("removeTakes")}
                  effect={cleanup?.takes}
                  disabled={busy}
                  testId="remove-takes"
                  marks={cleanup?.takesAt}
                  onMarks={p.onMarks}
                  onClick={() => act(api.removeTakes, "takes", cleanup?.takes.count ?? 0)}
                />
                <CleanupButton
                  label={t("removePauses")}
                  effect={cleanup?.pauses}
                  disabled={busy}
                  testId="remove-pauses"
                  marks={cleanup?.pausesAt}
                  onMarks={p.onMarks}
                  onClick={() =>
                    act(api.removePauses, "pauses", cleanup?.pauses.count ?? 0)
                  }
                />
                <CleanupButton
                  label={t("removeFillers")}
                  effect={cleanup?.fillers}
                  disabled={busy}
                  testId="remove-fillers"
                  marks={cleanup?.fillersAt}
                  onMarks={p.onMarks}
                  onClick={() =>
                    act(
                      api.removeFillers,
                      "fillers",
                      cleanup?.fillers.count ?? 0,
                    )
                  }
                />
              </div>
              <div className="text-head">
                <span className="panel-note">
                  {range
                    ? t("textSelected", { n: range[1] - range[0] + 1 })
                    : t("textHelp")}
                </span>
                {range && (
                  <button
                    className="soft danger"
                    onClick={cutSelection}
                    disabled={busy}
                    data-testid="cut-words"
                  >
                    {t("cutWords")}
                  </button>
                )}
                {fixTarget && !fixing && (
                  <button className="soft" onClick={() => setFixing(true)} disabled={busy} data-testid="fix-word-open">
                    {t("fixWord")}
                  </button>
                )}
              </div>
              {fixTarget && fixing && range && (
                <FixWord
                  key={`${fixTarget.asset}:${fixTarget.index}:${fixTarget.count}`}
                  target={fixTarget}
                  text={words.slice(range[0], range[1] + 1).map((w) => w.text).join(" ")}
                  onSnap={onSnap}
                  onError={onError}
                  onClose={() => setFixing(false)}
                />
              )}
              <div
                className="text-doc"
                dir="auto"
                tabIndex={0}
                ref={doc}
                onKeyDown={onKey}
                data-testid="text-doc"
              >
                {textItems(words).map((item, k) => {
                  if (item.kind === "break")
                    return <span key={k} className="text-break" />;
                  if (item.kind === "pause")
                    return (
                      <span
                        key={k}
                        className="text-pause"
                        title={t("pauseOf", { s: item.seconds })}
                      >
                        {"·· "}
                      </span>
                    );
                  const w = words[item.i];
                  const cls = ["tw"];
                  if (w.filler) cls.push("filler");
                  if (range && item.i >= range[0] && item.i <= range[1])
                    cls.push("sel");
                  if (item.i === playing) cls.push("now");
                  return (
                    <span
                      key={k}
                      className={cls.join(" ")}
                      data-word={item.i}
                      onMouseDown={(e) => {
                        e.preventDefault();
                        pick(item.i, e.shiftKey);
                      }}
                    >
                      {w.text}{" "}
                    </span>
                  );
                })}
              </div>
            </>
          )}
        </div>
      )}
    </aside>
  );
}

function CleanupButton(p: {
  label: string;
  effect?: { count: number; saved: Time };
  marks?: Span[];
  onMarks?: (m: Span[] | null) => void;
  disabled: boolean;
  testId: string;
  onClick: () => void;
}) {
  const t = useT();
  const n = p.effect?.count ?? 0;
  // See it before you cut: pointing at (or tabbing to) the button marks the
  // parts it would remove on the timeline.
  const show = () => n > 0 && p.marks && p.onMarks?.(p.marks);
  const hide = () => p.onMarks?.(null);
  return (
    <button
      className="cleanup-button"
      onClick={p.onClick}
      disabled={p.disabled || n === 0}
      data-testid={p.testId}
      title={n > 0 ? t("previewCuts") : undefined}
      onPointerEnter={show}
      onPointerLeave={hide}
      onFocus={show}
      onBlur={hide}
    >
      <span className="cleanup-label">{p.label}</span>
      <span className="cleanup-sub">
        {!p.effect
          ? "…"
          : n === 0
            ? t("noneFound")
            : t("cleanupCount", { n, s: shortSeconds(p.effect.saved) })}
      </span>
    </button>
  );
}
