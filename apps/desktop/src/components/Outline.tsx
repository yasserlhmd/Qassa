import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { moveCommand, partAt, swapped, type Outline } from "../outlineMath";
import { clock } from "../shortsMath";
import type { Snapshot, Time } from "../types";
import { TICKS_PER_SECOND } from "../types";

interface Props {
  snap: Snapshot;
  playhead: Time;
  onSeek: (t: Time) => void;
  onMoved: (title: string, after: Snapshot) => void;
  onError: (e: unknown) => void;
}

/** The video as a few parts, named by their first words. Click one to go
 * there; move it up or down to tell the story in another order. */
export function StoryOutline(p: Props) {
  const t = useT();
  const [outline, setOutline] = useState<Outline | null>(null);
  const [busy, setBusy] = useState(false);
  const { onError } = p;
  // After a move the list shows the swap the person made, rather than
  // splitting the new order afresh, so nothing jumps around (Silver: people
  // lose their place after an edit). Any other change reads the parts again.
  const keepFor = useRef<number | null>(null);

  useEffect(() => {
    if (keepFor.current === p.snap.revision) return;
    keepFor.current = null;
    api.storyOutline().then(setOutline, onError);
  }, [p.snap.revision, onError]);

  async function move(i: number, dir: -1 | 1) {
    if (!outline || busy) return;
    const command = moveCommand(outline, i, dir);
    if (!command) return;
    setBusy(true);
    try {
      const after = await api.execute(command);
      keepFor.current = after.revision;
      setOutline(swapped(outline, i, dir));
      p.onMoved(outline.parts[i].title, after);
    } catch (e) {
      onError(e);
    } finally {
      setBusy(false);
    }
  }

  if (!outline) return <p className="panel-note">…</p>;
  const parts = outline.parts;
  const now = partAt(parts, p.playhead);
  return (
    <>
      <p className="panel-note">{parts.length > 1 ? t("storyHelp") : t("storyOnePart")}</p>
      <ol className="story" data-testid="story">
        {parts.map((part, i) => (
          <li key={`${part.start}-${i}`} className={i === now ? "story-part now" : "story-part"} data-testid="story-part">
            <span className="story-num" aria-hidden="true">
              {i + 1}
            </span>
            <button className="story-main" onClick={() => p.onSeek(part.start)} title={t("watchMoment")}>
              <span className="story-title" dir="auto">
                {part.title}
              </span>
              <span className="story-meta">
                <bdi dir="ltr">
                  {clock(part.start)} · {Math.round((part.end - part.start) / TICKS_PER_SECOND)} {t("secondsShort")}
                </bdi>
              </span>
            </button>
            <span className="story-moves">
              <button
                className="ghost icon-only"
                onClick={() => move(i, -1)}
                disabled={busy || i === 0}
                title={t("moveUp")}
                aria-label={t("moveUp")}
                data-testid="part-up"
              >
                ↑
              </button>
              <button
                className="ghost icon-only"
                onClick={() => move(i, 1)}
                disabled={busy || i === parts.length - 1}
                title={t("moveDown")}
                aria-label={t("moveDown")}
                data-testid="part-down"
              >
                ↓
              </button>
            </span>
          </li>
        ))}
      </ol>
    </>
  );
}
