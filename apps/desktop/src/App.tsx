import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api";
import { Editor } from "./components/Editor";
import { Home } from "./components/Home";
import { LangContext, errorWords, initialLang, type Lang } from "./i18n";
import type { Snapshot } from "./types";
import { Mark } from "./components/Logo";
import { JoinRequest } from "./components/YourDevices";
import { startPrefSync } from "./syncedPrefs";

/** Home screen when no project is open, the editor otherwise. */
export default function App() {
  const [lang, setLangState] = useState<Lang>(initialLang);
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [startAt, setStartAt] = useState(0);
  /** A panel the editor opens right away, chosen on Home. */
  const [startPanel, setStartPanel] = useState<"stage3d" | undefined>(undefined);
  const [loaded, setLoaded] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  const setLang = useCallback((l: Lang) => {
    setLangState(l);
    try {
      localStorage.setItem("qassa.lang", l);
    } catch {
      /* storage unavailable */
    }
  }, []);

  useEffect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === "ar" ? "rtl" : "ltr";
  }, [lang]);

  // Sync: other devices' changes to the open project wait until it closes,
  // and a few settings follow the person to every device.
  const openPath = snap?.projectPath ?? null;
  const lastPath = useRef<string | null>(null);
  useEffect(() => {
    if (openPath === lastPath.current) return;
    api.syncProject(openPath, lastPath.current).catch(() => {});
    lastPath.current = openPath;
  }, [openPath]);
  useEffect(() => startPrefSync((l) => (l === "en" || l === "ar") && setLangState(l)), []);

  // Read through a ref: a new language must not make a new `fail` (that would load the project again).
  const langNow = useRef(lang);
  langNow.current = lang;
  const fail = useCallback((e: unknown) => {
    setMessage(errorWords(langNow.current, e));
    window.setTimeout(() => setMessage(null), 5000);
  }, []);

  useEffect(() => {
    api
      .getProject()
      .then((s) => setSnap(s.projectPath ? s : null))
      .catch(fail)
      .finally(() => setLoaded(true));
  }, [fail]);

  async function close() {
    try {
      await api.closeProject();
    } catch (e) {
      fail(e);
    }
    setSnap(null);
  }

  return (
    <LangContext.Provider value={{ lang, setLang }}>
      {!loaded ? (
        <div className="loading" aria-label="Qassa"><Mark size={72} /></div>
      ) : snap ? (
        <Editor snap={snap} startAt={startAt} startPanel={startPanel} onSnap={setSnap} onClose={close} onError={fail} />
      ) : (
        <Home
          onOpen={(s, at, panel) => {
            setStartAt(at ?? 0);
            setStartPanel(panel);
            setSnap(s);
          }}
          onError={fail}
        />
      )}
      <JoinRequest />
      {message && (
        <div className="toast toast-error" role="alert">
          {message}
        </div>
      )}
    </LangContext.Provider>
  );
}
