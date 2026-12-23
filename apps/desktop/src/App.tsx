import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type ProjectSummary } from "./api";
import { savedView, saveView, type View } from "./chatStore";
import { Editor } from "./components/Editor";
import { Home, type OpenWith } from "./components/Home";
import { Sidebar } from "./components/Sidebar";
import { LangContext, errorWords, initialLang, type Lang } from "./i18n";
import type { Snapshot } from "./types";
import { Mark } from "./components/Logo";
import { JoinRequest, OpenElsewhere } from "./components/YourDevices";
import { startPrefSync } from "./syncedPrefs";

const SIDE_KEY = "qassa.side";
/** Below these widths the side list lies over the page instead of beside it. */
const HOME_WIDE = 900;
const VIDEO_WIDE = 1180;

function useWidth(): number {
  const [w, setW] = useState(() => window.innerWidth);
  useEffect(() => {
    const on = () => setW(window.innerWidth);
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  return w;
}

/** One app shell, the way a chat app is built: your videos on the side, and
 * beside them either the opening screen or one video with its own chat. */
export default function App() {
  const [lang, setLangState] = useState<Lang>(initialLang);
  const [snap, setSnap] = useState<Snapshot | null>(null);
  /** What the open video starts with; `n` makes every opening a fresh editor. */
  const [opened, setOpened] = useState<OpenWith & { n: number }>({ n: 0 });
  const [home, setHome] = useState<{ n: number; first?: string }>({ n: 0 });
  const [loaded, setLoaded] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [projects, setProjects] = useState<ProjectSummary[] | null>(null);
  const [view, setViewState] = useState<View>(savedView);
  const [locked, setLocked] = useState(false);
  const [elsewhere, setElsewhere] = useState<{ name: string; go: () => void } | null>(null);

  const setView = useCallback((v: View) => {
    setViewState(v);
    saveView(v);
  }, []);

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

  // The side list: read again whenever a video opens, closes, is renamed or
  // saved (its length and place change), or arrives from another device.
  const savedRef = useRef(0);
  if (snap && !snap.dirty) savedRef.current = snap.revision;
  const saved = savedRef.current;
  useEffect(() => {
    let live = true;
    const load = () =>
      api.listProjects().then(
        (all) => live && setProjects(all),
        (e) => {
          if (!live) return;
          setProjects((old) => old ?? []);
          fail(e);
        },
      );
    load();
    const off = listen("sync-changed", load);
    return () => {
      live = false;
      off.then((f) => f());
    };
  }, [openPath, saved, fail]);

  // The side list lies beside the page when there is room, over it otherwise.
  const width = useWidth();
  const over = document.documentElement.classList.contains("phone") || width < (snap ? VIDEO_WIDE : HOME_WIDE);
  const [docked, setDocked] = useState(() => {
    try {
      return localStorage.getItem(SIDE_KEY) !== "0";
    } catch {
      return true;
    }
  });
  const [drawer, setDrawer] = useState(false);
  useEffect(() => setDrawer(false), [over, openPath]);
  const sideOpen = over ? drawer : docked;
  const setSide = (open: boolean) => {
    if (over) return setDrawer(open);
    setDocked(open);
    try {
      localStorage.setItem(SIDE_KEY, open ? "1" : "0");
    } catch {
      /* storage unavailable */
    }
  };

  const open = useCallback((s: Snapshot, w: OpenWith = {}) => {
    setOpened((o) => ({ ...w, n: o.n + 1 }));
    // A message carried to the opening screen is used up.
    setHome((h) => ({ n: h.n + 1 }));
    // Begun by talking: it goes on as a chat, wherever the last video was left.
    if (w.said || w.ask) setView("chat");
    setSnap(s);
  }, [setView]);

  /** Closes the open video, which saves it. */
  async function close() {
    try {
      await api.closeProject();
    } catch (e) {
      fail(e);
    }
    setSnap(null);
    setLocked(false);
  }

  async function goHome(first?: string) {
    setDrawer(false);
    if (snap) await close();
    setHome((h) => ({ n: h.n + 1, first }));
  }

  /** Opens a video, first asking if another device has it open right now. */
  async function openVideo(path: string, at?: number) {
    const go = async () => {
      setElsewhere(null);
      setDrawer(false);
      setLoaded(false);
      try {
        if (snap) await close();
        open(await api.openProject(path), { at });
      } catch (e) {
        fail(e);
      } finally {
        setLoaded(true);
      }
    };
    const name = await api.syncOpenElsewhere(path).catch(() => null);
    if (name) setElsewhere({ name, go });
    else await go();
  }

  // Editing by hand takes the whole window.
  const showSide = !(snap && view === "studio");

  return (
    <LangContext.Provider value={{ lang, setLang }}>
      <div className="shell">
        {showSide && (
          <Sidebar
            open={sideOpen}
            over={over}
            projects={projects}
            current={openPath}
            locked={locked}
            onClose={() => setSide(false)}
            onNew={() => goHome()}
            onOpenVideo={openVideo}
            onError={fail}
          />
        )}
        <div className="shell-main">
          {!loaded ? (
            <div className="loading" aria-label="Qassa"><Mark size={72} /></div>
          ) : snap ? (
            <Editor
              key={opened.n}
              snap={snap}
              startAt={opened.at}
              startPanel={opened.panel}
              startAsk={opened.ask}
              startSaid={opened.said}
              startPlaying={opened.play}
              view={view}
              onView={setView}
              sideOpen={sideOpen}
              onSide={() => setSide(true)}
              onSnap={setSnap}
              onClose={close}
              onNewVideo={goHome}
              onBusy={setLocked}
              onError={fail}
            />
          ) : (
            <Home key={home.n} first={home.first} projects={projects} sideOpen={sideOpen} onSide={() => setSide(true)} onOpen={open} onOpenVideo={openVideo} onError={fail} />
          )}
        </div>
      </div>
      {elsewhere && <OpenElsewhere name={elsewhere.name} onOpen={elsewhere.go} onCancel={() => setElsewhere(null)} />}
      <JoinRequest />
      {message && (
        <div className="toast toast-error" role="alert">
          {message}
        </div>
      )}
    </LangContext.Provider>
  );
}
