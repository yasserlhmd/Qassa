import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import { useT } from "../i18n";
import type { Snapshot } from "../types";
import { PhoneIcon } from "./Icons";

/** One click: 9:16, every clip filling the frame and following the face. */
export function VerticalButton(p: { disabled: boolean; onSnap: (s: Snapshot) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const [progress, setProgress] = useState<number | null>(null);
  const { onSnap, onError } = p;

  useEffect(() => {
    const unProgress = listen<{ progress: number }>("reframe-progress", (e) => setProgress(e.payload.progress));
    const unDone = listen<{ error: string | null; cancelled: boolean }>("reframe-done", async (e) => {
      setProgress(null);
      if (e.payload.error) onError(e.payload.error);
      else if (!e.payload.cancelled) onSnap(await api.getProject());
    });
    return () => {
      unProgress.then((f) => f());
      unDone.then((f) => f());
    };
  }, [onSnap, onError]);

  async function click() {
    if (progress !== null) return api.cancelVertical();
    setProgress(0);
    try {
      await api.makeVertical();
    } catch (e) {
      setProgress(null);
      onError(e);
    }
  }

  const busy = progress !== null;
  return (
    <button
      className={busy ? "soft icon-text wide-label active" : "soft icon-text wide-label"}
      onClick={click}
      disabled={p.disabled}
      title={busy ? t("stopFinding") : t("makeVerticalHint")}
      data-testid="make-vertical"
    >
      <PhoneIcon />
      <span>{busy ? t("findingFaces", { pct: Math.round(progress * 100) }) : t("makeVertical")}</span>
    </button>
  );
}
