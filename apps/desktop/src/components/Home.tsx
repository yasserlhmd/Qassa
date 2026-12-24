import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, type ProjectSummary, type VideoFormat } from "../api";
import { savedMode, saveMode } from "../chatStore";
import { turnId, type SayTurn } from "../chatTurns";
import { useLang, useT, type Key } from "../i18n";
import { draftName } from "../ideaMath";
import { readIntent, shapeFrom, shapeOf, type Maker } from "../intent";
import { pickMedia } from "../pick";
import { isIos, isPhone, isWeb, offered } from "../platform";
import { SLASH_REQUESTS, WEB_TOOLS } from "../replyMath";
import { TEMPLATES, type Template } from "../titlesMath";
import type { Snapshot } from "../types";
import { fileName } from "../types";
import { AdMaker } from "./AdMaker";
import { ComingUp } from "./ComingUp";
import { Composer, type AddItem, type SlashItem } from "./Composer";
import { IdeaChat, type IdeaChatHandle } from "./IdeaChat";
import { IdeaMaker } from "./IdeaMaker";
import { BulbIcon, CalendarIcon, FilmIcon, FolderIcon, MediaIcon, MegaphoneIcon, MenuIcon, NoteIcon, PlusIcon, SparkIcon } from "./Icons";
import { NoFilming } from "./NoFilming";
import { Prompter, openRecording } from "./Prompter";
import { SayBubble } from "./SayBubble";
import { SeriesPanel } from "./Series";
import { UpdateBanner } from "./UpdateBanner";

/** What a new video opens with. */
export interface OpenWith {
  /** Where the playhead goes (a place found by searching). */
  at?: number;
  panel?: "stage3d";
  /** A request Qassa takes up as soon as the video is open. */
  ask?: string;
  /** What was already said, kept in the video's own chat. */
  said?: SayTurn[];
  /** Starts playing at once: a video Qassa just made is there to be watched. */
  play?: boolean;
}

type Sheet = Maker | "coming" | "idea";

/** The opening screen: one question and one message box. Whatever is typed,
 * dropped or picked becomes a video with its own chat. Every other way to
 * start is under "+". */
export function Home(p: {
  projects: ProjectSummary[] | null;
  /** A first message, carried here from another video's chat. */
  first?: string;
  sideOpen: boolean;
  onSide: () => void;
  onOpen: (snap: Snapshot, w?: OpenWith) => void;
  onOpenVideo: (path: string) => void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const { lang } = useLang();
  const { onOpen, onError } = p;
  const web = isWeb();
  const [text, setText] = useState("");
  const [files, setFiles] = useState<string[]>([]);
  const [mode, setModeState] = useState(() => (savedMode() === "action" ? ("action" as const) : ("plan" as const)));
  const [said, setSaid] = useState<SayTurn[]>([]);
  const [idea, setIdea] = useState<{ id: number; request: string; topic: string } | null>(null);
  /** An edit asked for before there were clips. */
  const [pending, setPending] = useState<string | null>(null);
  const [working, setWorking] = useState(false);
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const [topic, setTopic] = useState<string | undefined>(undefined);
  const [dropping, setDropping] = useState(false);
  /** The last recording the teleprompter saved, still shown after it closes. */
  const [recording, setRecording] = useState<{ path: string; format: VideoFormat } | null>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const ideaChat = useRef<IdeaChatHandle>(null);
  const end = useRef<HTMLDivElement>(null);
  const now = useRef({ pending, sheet });
  now.current = { pending, sheet };

  const talking = said.length > 0 || idea !== null;
  useEffect(() => {
    if (talking) end.current?.scrollIntoView({ block: "end" });
  });

  const say = (request: string, words: string, offer?: SayTurn["offer"]) => setSaid((all) => [...all, { kind: "say", id: turnId(), request, text: words, offer }]);

  /** The clips and the words become a video; its chat takes the words up. */
  const make = useCallback(
    async (request: string, paths: string[]) => {
      setWorking(true);
      try {
        const asked = shapeFrom(request);
        const stem = fileName(paths[0]).replace(/\.[^.]+$/, "");
        await api.createProject(asked ?? "vertical", draftName(request, stem));
        let snap = await api.importMedia(paths);
        // No shape asked for: the video takes the shape of what was filmed.
        const first = Object.values(snap.timeline.assets).find((a) => a.kind !== "audio" && a.width > 0);
        const shape = !asked && first ? shapeOf(first.width, first.height) : null;
        if (shape && shape !== "vertical") snap = await api.setShape(snap, shape);
        onOpen(snap, { ask: request || undefined });
      } catch (e) {
        setWorking(false);
        onError(e);
      }
    },
    [onOpen, onError],
  );

  const addFiles = useCallback(
    (paths: string[]) => {
      if (paths.length === 0) return;
      const waiting = now.current.pending;
      if (waiting) {
        setPending(null);
        void make(waiting, paths);
      } else {
        setFiles((f) => [...f, ...paths.filter((x) => !f.includes(x))]);
        if (!isPhone()) input.current?.focus();
      }
    },
    [make],
  );
  const choose = (fromFiles = false) => pickMedia(fromFiles).then(addFiles, onError);

  // Files dropped anywhere on the page join the message (the makers take their own).
  useEffect(() => {
    const un = getCurrentWebview().onDragDropEvent((e) => {
      if (now.current.sheet) return setDropping(false);
      if (e.payload.type === "enter" || e.payload.type === "over") setDropping(true);
      else {
        setDropping(false);
        if (e.payload.type === "drop") addFiles(e.payload.paths);
      }
    });
    return () => {
      un.then((f) => f());
    };
  }, [addFiles]);

  function openSheet(which: Sheet, about?: string) {
    setTopic(about);
    setSheet(which);
  }

  function submit(request: string) {
    request = request.trim();
    if (working) return;
    if (files.length) {
      setText("");
      return void make(request, files);
    }
    if (!request) return;
    setText("");
    if (idea && ideaChat.current?.say(request)) return;
    const intent = readIntent(request, { footage: false, videos: p.projects ?? [] });
    switch (intent.kind) {
      case "idea":
        return setIdea({ id: turnId(), request, topic: intent.topic });
      case "maker":
        return openSheet(intent.maker);
      case "open":
        return p.onOpenVideo(intent.path);
      case "scene":
        if (!offered("stage3d")) return say(request, t("sayScene3dElsewhere"));
        setWorking(true);
        return void api
          .createProject(shapeFrom(request) ?? "vertical", draftName(request, t("untitled")))
          .then((snap) => onOpen(snap, { ask: request }), (e) => {
            setWorking(false);
            onError(e);
          });
      case "say":
        return say(request, t(intent.what === "hello" ? "sayHello" : intent.what === "thanks" ? "sayThanks" : "sayHelp"));
      case "do":
        if (intent.what === "yes" && pending) return void choose();
        return say(request, t(intent.what === "no" ? "sayHello" : "sayHelp"));
      default:
        setPending(request);
        say(request, t("sayNeedClips"), "addClips");
    }
  }

  // A message brought from another video's chat is taken up once.
  const taken = useRef(false);
  useEffect(() => {
    if (taken.current || !p.first) return;
    taken.current = true;
    submit(p.first);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function create(format: VideoFormat, tpl?: Template) {
    try {
      onOpen(await api.createProject(format, tpl ? t(tpl.title) : t("untitled"), tpl?.captions));
    } catch (e) {
      onError(e);
    }
  }

  const add: AddItem[] = [
    { id: "home-add-clips", icon: <MediaIcon />, label: t("vibeAddClips"), go: () => void choose() },
    ...(isIos() ? [{ id: "home-add-files", icon: <FolderIcon />, label: t("vibeAddFiles"), go: () => void choose(true) }] : []),
    { id: "make-from-idea", icon: <BulbIcon />, label: t("ideaMake"), go: () => openSheet("idea"), ai: true },
    { id: "make-no-filming", icon: <SparkIcon />, label: t("nfMake"), go: () => openSheet("noFilming"), ai: true },
    { id: "make-ad", icon: <MegaphoneIcon />, label: t("adMake"), go: () => openSheet("ad"), ai: true },
    { id: "home-prompter", icon: <NoteIcon />, label: t("startPrompter"), go: () => openSheet("prompter") },
    { id: "new-episode", icon: <FilmIcon />, label: t("newEpisode"), go: () => openSheet("episode") },
    { id: "home-coming", icon: <CalendarIcon />, label: t("vibeComing"), go: () => openSheet("coming") },
    { id: "new-video", icon: <PlusIcon />, label: t("vibeNewBlank"), go: () => openSheet("blank") },
  ];
  const slash: SlashItem[] = SLASH_REQUESTS.filter((r) => !web || WEB_TOOLS.has(r.tool)).map((r) => ({
    id: r.id,
    label: t(`slash_${r.id}` as Key),
    go: () => (r.fill ? setText(r[lang]) : submit(r[lang])),
  }));
  const starters = t(web ? "vibeStartersWeb" : "vibeStarters").split("|");
  const recent = (p.projects ?? []).slice(0, 3);

  const composer = (
    <Composer
      value={text}
      onChange={setText}
      onSend={() => submit(text)}
      placeholder={t(files.length ? "vibePlaceholderFiles" : idea ? "vibePlaceholderAnswer" : "vibePlaceholder")}
      mode={mode}
      modes={["plan", "action"]}
      onMode={(m) => {
        setModeState(m === "action" ? "action" : "plan");
        saveMode(m);
      }}
      working={working}
      files={files}
      onDropFile={(f) => setFiles((all) => all.filter((x) => x !== f))}
      add={add}
      slash={slash}
      autoFocus={!isPhone()}
      input={input}
      hint={talking ? undefined : t("vibeSlashTip")}
    />
  );

  return (
    <div className={dropping ? "home app-drop dropping" : "home"} data-drop-text={t("dropOverlay")} data-talking={talking || undefined}>
      <header className="home-bar">
        {!p.sideOpen && (
          <button className="ghost icon-only" onClick={p.onSide} aria-label={t("sideOpen")} title={t("sideOpen")} data-testid="side-open">
            <MenuIcon />
          </button>
        )}
      </header>

      <div className="home-scroll">
        <div className="home-notes">
          <UpdateBanner onError={onError} />
          {recording && sheet !== "prompter" && (
            <p className="panel-note home-recording" data-testid="home-recording" aria-live="polite">
              <span>{t("prompterSavedAfter", { name: fileName(recording.path) })}</span>
              <button className="soft" onClick={() => openRecording(recording.path, recording.format).then((snap) => onOpen(snap), onError)} data-testid="home-recording-open">
                {t("prompterOpenEditor")}
              </button>
              <button className="link desktop-only" onClick={() => revealItemInDir(recording.path).catch(onError)}>
                {t("showInFolder")}
              </button>
              <button className="ghost" onClick={() => setRecording(null)} aria-label={t("close")} title={t("close")}>
                ✕
              </button>
            </p>
          )}
        </div>
        {!talking ? (
          <section className="hello" aria-labelledby="start-title">
            <h1 id="start-title">{t("vibeHello")}</h1>
            <p>{t("vibeHelloSub")}</p>
            {composer}
            {files.length === 0 && !text && (
              <>
                <div className="starters" aria-label={t("vibeStartersLabel")}>
                  {starters.map((s) => (
                    <button key={s} className="starter" onClick={() => submit(s)} disabled={working} data-testid="starter">
                      {s}
                    </button>
                  ))}
                </div>
                {recent.length > 0 && (
                  <div className="recents">
                    <span className="field-label">{t("vibeContinue")}</span>
                    {recent.map((v) => (
                      <button key={v.path} className="chip" onClick={() => p.onOpenVideo(v.path)} data-testid="recent-video">
                        <bdi>{v.name}</bdi>
                      </button>
                    ))}
                  </div>
                )}
                {web && (
                  <p className="web-note" data-testid="web-note">
                    <span>{t("vibeWebHere")}</span>
                    <span>{t("vibeWebThere")}</span>
                  </p>
                )}
              </>
            )}
          </section>
        ) : (
          <ol className="chat-list home-chat" aria-live="polite" data-testid="home-chat">
            {said.map((turn, i) => (
              <li key={turn.id} className="chat-turn" data-kind="say">
                <SayBubble turn={turn}>
                  {turn.offer === "addClips" && i === said.length - 1 && !idea && (
                    <button className="primary icon-text" onClick={() => choose()} disabled={working} data-testid="say-add-clips">
                      <PlusIcon />
                      {t("vibeAddClips")}
                    </button>
                  )}
                </SayBubble>
              </li>
            ))}
            {idea && (
              <IdeaChat
                key={idea.id}
                handle={ideaChat}
                request={idea.request}
                topic={idea.topic}
                onFilm={(about) => openSheet("idea", about)}
                onMade={(snap, turns) => onOpen(snap, { said: turns, play: true })}
                onBusy={setWorking}
                onError={onError}
              />
            )}
          </ol>
        )}
        <div ref={end} />
      </div>
      {talking && <div className="home-dock">{composer}</div>}

      {sheet === "prompter" && (
        <Prompter onClose={() => setSheet(null)} onOpen={(snap) => onOpen(snap)} onError={onError} onSaved={(path, format) => setRecording({ path, format })} />
      )}
      {sheet === "ad" && <AdMaker onClose={() => setSheet(null)} onOpen={(snap) => onOpen(snap)} onError={onError} />}
      {sheet === "episode" && <SeriesPanel onClose={() => setSheet(null)} onOpen={(snap) => onOpen(snap)} onError={onError} />}
      {sheet === "noFilming" && (
        <NoFilming
          onClose={() => setSheet(null)}
          onOpen={(snap) => onOpen(snap)}
          onError={onError}
          onIdea={() => openSheet("idea")}
          onStage3d={(format) => {
            setSheet(null);
            api.createProject(format, t("untitled")).then((snap) => onOpen(snap, { panel: "stage3d" }), onError);
          }}
        />
      )}
      {sheet === "idea" && <IdeaMaker topic={topic} onClose={() => setSheet(null)} onOpen={(snap) => onOpen(snap)} onError={onError} />}
      {sheet === "coming" && (
        <div className="modal-backdrop" onClick={() => setSheet(null)}>
          <div className="modal coming-modal" onClick={(e) => e.stopPropagation()}>
            <ComingUp onMake={(about) => openSheet("idea", about)} onError={onError} />
            <div className="modal-row">
              <span className="grow" />
              <button className="primary" onClick={() => setSheet(null)} data-testid="coming-close">
                {t("close")}
              </button>
            </div>
          </div>
        </div>
      )}
      {sheet === "blank" && (
        <div className="modal-backdrop" onClick={() => setSheet(null)}>
          <div className="modal format-picker" onClick={(e) => e.stopPropagation()}>
            <div className="modal-title">{t("whatMaking")}</div>
            <div className="field-label">{t("pickJob")}</div>
            <div className="templates">
              {TEMPLATES.map((tpl) => (
                <button key={tpl.id} className="template-card" onClick={() => create(tpl.format, tpl)} data-template={tpl.id}>
                  <span className={`template-frame shape-${tpl.format}`}>
                    <span className={`template-cap cap-${tpl.captions.look} cap-${tpl.captions.place}`}>
                      <span>Aa</span> <span className="cap-on">Bb</span>
                    </span>
                  </span>
                  <span className="format-title">{t(tpl.title)}</span>
                  <span className="format-hint">{t(tpl.hint)}</span>
                </button>
              ))}
            </div>
            <div className="field-label">{t("pickShape")}</div>
            <div className="formats formats-small">
              <FormatCard shape="vertical" title={t("vertical")} hint={t("verticalHint")} onPick={create} />
              <FormatCard shape="landscape" title={t("landscape")} hint={t("landscapeHint")} onPick={create} />
              <FormatCard shape="square" title={t("square")} hint={t("squareHint")} onPick={create} />
            </div>
            <button className="ghost" onClick={() => setSheet(null)}>
              {t("cancel")}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

function FormatCard(p: { shape: VideoFormat; title: string; hint: string; onPick: (f: VideoFormat) => void }) {
  return (
    <button className="format-card" onClick={() => p.onPick(p.shape)} data-format={p.shape}>
      <span className={`format-shape shape-${p.shape}`} />
      <span className="format-title">{p.title}</span>
      <span className="format-hint">{p.hint}</span>
    </button>
  );
}
