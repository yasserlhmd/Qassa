import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { UPDATE_KEY, dueForCheck, readUpdatePrefs, worthShowing, type UpdatePrefs } from "../updateMath";

function load(): UpdatePrefs {
  try {
    return readUpdatePrefs(localStorage.getItem(UPDATE_KEY));
  } catch {
    return {};
  }
}
function store(p: UpdatePrefs) {
  try {
    localStorage.setItem(UPDATE_KEY, JSON.stringify(p));
  } catch {
    /* storage unavailable */
  }
}

/** A quiet line on Home when a newer Qassa is out: update and restart, later,
 * or skip this version. Checks GitHub at most once a day. */
export function UpdateBanner(p: { onError: (e: unknown) => void }) {
  const t = useT();
  const [found, setFound] = useState<{ version: string } | null>(null);
  const [progress, setProgress] = useState<number | null>(null);

  useEffect(() => {
    const prefs = load();
    if (!dueForCheck(prefs, Date.now())) return;
    let alive = true;
    api
      .updateCheck()
      .then((u) => {
        store({ ...load(), lastCheck: Date.now() });
        if (alive && u && worthShowing(load(), u.version)) setFound({ version: u.version });
      })
      .catch(() => {
        /* offline or GitHub unreachable: try again another day */
      });
    return () => {
      alive = false;
    };
  }, []);

  if (!found) return null;

  async function install() {
    setProgress(0);
    const stop = await listen<number>("update-progress", (e) => setProgress(e.payload));
    try {
      await api.updateInstall();
    } catch (e) {
      setProgress(null);
      p.onError(e);
    } finally {
      stop();
    }
  }

  return (
    <p className="panel-note home-update" data-testid="home-update" aria-live="polite">
      <span>{progress === null ? t("updateReady", { v: found.version }) : t("updateGetting", { n: Math.round(progress * 100) })}</span>
      {progress === null && (
        <>
          <button className="primary" onClick={install}>
            {t("updateNow")}
          </button>
          <button className="ghost" onClick={() => setFound(null)}>
            {t("updateLater")}
          </button>
          <button
            className="link"
            onClick={() => {
              store({ ...load(), skip: found.version });
              setFound(null);
            }}
          >
            {t("updateSkip")}
          </button>
        </>
      )}
    </p>
  );
}
