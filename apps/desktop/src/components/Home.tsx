import { useEffect, useRef, useState } from "react";
import { useDismiss } from "../hooks";
import { api, type FoundVideo, type ProjectSummary, type VideoFormat } from "../api";
import { LangContext, ago, useT } from "../i18n";
import { useContext } from "react";
import type { Snapshot } from "../types";
import { fileName, formatClock } from "../types";
import { MegaphoneIcon, PlusIcon } from "./Icons";
import { BrandForm } from "./BrandForm";
import { BrandProfiles } from "./BrandProfiles";
import { AiModels } from "./AiModels";
import { YourVoice } from "./YourVoice";
import { isAndroid, offered } from "../platform";
import { YourPresenter } from "./Presenter";
import { DeviceScreen } from "./DeviceScreen";
import { UpdateBanner } from "./UpdateBanner";
import { Prompter, openRecording } from "./Prompter";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { OpenElsewhere, YourDevices, useSyncStatus } from "./YourDevices";
import { listen } from "@tauri-apps/api/event";
import { TEMPLATES, type Template } from "../titlesMath";
import { DEFAULT_BRAND, type Brand } from "../types";
import { Logo } from "./Logo";
// Ad maker
import { AdMaker } from "./AdMaker";
// Make a video from an idea
import { IdeaMaker } from "./IdeaMaker";
import { BulbIcon } from "./Icons";
// Series
import { FilmIcon } from "./Icons";
import { SeriesPanel } from "./Series";
// Coming up
import { ComingUp } from "./ComingUp";
// No filming
import { NoFilming } from "./NoFilming";
import { StockSettings } from "./StockSettings";
import { SparkIcon } from "./Icons";

interface Props {
  /** `at`: where to put the playhead, when opened from a search. */
  onOpen: (snap: Snapshot, at?: number, panel?: "stage3d") => void;
  onError: (e: unknown) => void;
}

/** The start screen: your videos, newest first, and a big "New video". */
export function Home({ onOpen, onError }: Props) {
  const t = useT();
  const { lang, setLang } = useContext(LangContext);
  const [projects, setProjects] = useState<ProjectSummary[] | null>(null);
  const [picking, setPicking] = useState(false);
  const [branding, setBranding] = useState<Brand | null>(null);
  const [models, setModels] = useState(false);
  const [voice, setVoice] = useState(false);
  const [presenter, setPresenter] = useState(false);
  const [device, setDevice] = useState(false);
  const [prompter, setPrompter] = useState(false);
  const [adMaker, setAdMaker] = useState(false);
  // Make a video from an idea
  const [ideaMaker, setIdeaMaker] = useState(false);
  // Series
  const [series, setSeries] = useState(false);
  // No filming
  const [noFilming, setNoFilming] = useState(false);
  const [stockSettings, setStockSettings] = useState(false);
  /** The idea it starts with, from "Coming up". */
  const [ideaTopic, setIdeaTopic] = useState<string | undefined>(undefined);
  /** The last recording the teleprompter saved, still shown after it closes. */
  const [recording, setRecording] = useState<{ path: string; format: VideoFormat } | null>(null);
  const [devices, setDevices] = useState(false);
  const [elsewhere, setElsewhere] = useState<{ name: string; go: () => void } | null>(null);
  const sync = useSyncStatus();
  const syncedWith = sync?.enabled ? sync.devices.filter((d) => !d.me).length : 0;
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<FoundVideo[] | null>(null);

  // Search what was said, a moment after typing stops.
  useEffect(() => {
    const q = query.trim();
    if (q.length < 2) {
      setFound(null);
      return;
    }
    let live = true;
    const id = setTimeout(() => {
      api.searchLibrary(q).then((f) => live && setFound(f), onError);
    }, 300);
    return () => {
      live = false;
      clearTimeout(id);
    };
  }, [query, onError]);

  /** Opens a project, first asking if another device has it open right now. */
  async function openChecked(path: string, at?: number) {
    const go = async () => {
      setElsewhere(null);
      try {
        onOpen(await api.openProject(path), at);
      } catch (e) {
        onError(e);
      }
    };
    const name = await api.syncOpenElsewhere(path).catch(() => null);
    if (name) setElsewhere({ name, go });
    else await go();
  }

  async function openAt(path: string, at: number) {
    await openChecked(path, at);
  }

  async function openBrand() {
    try {
      setBranding((await api.getBrand()) ?? DEFAULT_BRAND);
    } catch (e) {
      onError(e);
    }
  }

  async function saveBrand(b: Brand) {
    try {
      await api.saveBrand(b, false);
      setBranding(b);
    } catch (e) {
      onError(e);
    }
  }

  useEffect(() => {
    const load = () =>
      api.listProjects().then(setProjects).catch((e) => {
        setProjects([]);
        onError(e);
      });
    load();
    // Videos made or changed on another device show up here.
    const off = listen("sync-changed", load);
    return () => {
      off.then((f) => f());
    };
  }, [onError]);

  async function create(format: VideoFormat, tpl?: Template) {
    try {
      onOpen(await api.createProject(format, tpl ? t(tpl.title) : t("untitled"), tpl?.captions));
    } catch (e) {
      onError(e);
    }
  }

  async function open(p: ProjectSummary) {
    await openChecked(p.path);
  }

  return (
    <div className="home">
      <header className="home-top">
        <div>
          <Logo size={44} />
          <div className="tagline">{t("appTagline")}</div>
        </div>
        <span className="home-actions">
          <button className="soft" onClick={() => setPrompter(true)} data-testid="home-prompter">
            {t("prompterButton")}
          </button>
          <SettingsMenu
            synced={syncedWith}
            items={[
              { id: "home-brand", label: t("yourBrand"), go: openBrand },
              { id: "home-series", label: t("yourSeries"), go: () => setSeries(true) },
              { id: "home-voice", label: t("yourVoice"), go: () => setVoice(true) },
              { id: "home-presenter", label: t("yourPresenter"), go: () => setPresenter(true) },
              { id: "home-ai", label: t("aiModels"), go: () => setModels(true) },
              { id: "home-stock", label: t("stockTitle"), go: () => setStockSettings(true) },
              { id: "home-sync", label: t("syncTitle"), go: () => setDevices(true), badge: syncedWith > 0 ? syncedWith + 1 : 0 },
              { id: "home-device", label: t("devButton"), go: () => setDevice(true) },
            ].filter((i) => offered(i.id))}
          />
          <button className="ghost" onClick={() => setLang(lang === "ar" ? "en" : "ar")}>
            {t("language")}
          </button>
        </span>
      </header>

      <UpdateBanner onError={onError} />

      {recording && !prompter && (
        <p className="panel-note home-recording" data-testid="home-recording" aria-live="polite">
          <span>{t("prompterSavedAfter", { name: fileName(recording.path) })}</span>
          <button
            className="soft"
            onClick={() => openRecording(recording.path, recording.format).then((snap) => onOpen(snap), onError)}
            data-testid="home-recording-open"
          >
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

      <input
        className="home-search"
        type="search"
        dir="auto"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder={t("searchSaid")}
        aria-label={t("searchSaid")}
        data-testid="library-search"
      />
      {found && (
        <div className="search-results" data-testid="search-results">
          {found.length === 0 && <p className="home-empty">{t("searchNothing", { q: query.trim() })}</p>}
          {found.map((v) => (
            <div key={v.path} className="search-video">
              <div className="search-video-name">{v.name}</div>
              {v.hits.map((h) => (
                <button key={h.start} className="search-hit" onClick={() => openAt(v.path, h.start)} data-testid="search-hit">
                  <bdi dir="ltr" className="search-time">{formatClock(h.start)}</bdi>
                  <span dir="auto">
                    {h.before && `…${h.before} `}
                    <mark>{h.said}</mark>
                    {h.after && ` ${h.after}…`}
                  </span>
                </button>
              ))}
            </div>
          ))}
        </div>
      )}

      <ComingUp
        onMake={(topic) => {
          setIdeaTopic(topic);
          setIdeaMaker(true);
        }}
        onError={onError}
      />

      <h2 className="home-title">{t("myVideos")}</h2>
      <div className="project-grid">
        <button className="project-card new-card" onClick={() => setPicking(true)} data-testid="new-video">
          <span className="new-plus">
            <PlusIcon size={36} />
          </span>
          <span className="project-name">{t("newVideo")}</span>
        </button>
        <button className="project-card new-card make-ad-card" onClick={() => setAdMaker(true)} data-testid="make-ad">
          <span className="new-plus">
            <MegaphoneIcon size={36} />
          </span>
          <span className="project-name">{t("adMake")}</span>
          <span className="project-meta">{t("adMakeHint")}</span>
        </button>
        {/* Make a video from an idea */}
        <button className="project-card new-card make-idea-card" onClick={() => {
            setIdeaTopic(undefined);
            setIdeaMaker(true);
          }}
          data-testid="make-from-idea">
          <span className="new-plus">
            <BulbIcon size={36} />
          </span>
          <span className="project-name">{t("ideaMake")}</span>
          <span className="project-meta">{t("ideaMakeHint")}</span>
        </button>
        {/* No filming */}
        <button className="project-card new-card no-filming-card" onClick={() => setNoFilming(true)} data-testid="make-no-filming">
          <span className="new-plus">
            <SparkIcon size={36} />
          </span>
          <span className="project-name">{t("nfMake")}</span>
          <span className="project-meta">{t("nfMakeHint")}</span>
        </button>
        {/* Series */}
        <button className="project-card new-card new-episode-card" onClick={() => setSeries(true)} data-testid="new-episode">
          <span className="new-plus">
            <FilmIcon size={36} />
          </span>
          <span className="project-name">{t("newEpisode")}</span>
          <span className="project-meta">{t("newEpisodeHint")}</span>
        </button>
        {projects?.map((p) => (
          <button key={p.path} className="project-card" onClick={() => open(p)} title={p.path}>
            <Thumbnail project={p} />
            <span className="project-name">{p.name}</span>
            <span className="project-meta">
              <bdi dir="ltr">{formatClock(p.duration)}</bdi> · {ago(lang, p.modified)}
            </span>
          </button>
        ))}
      </div>
      {projects?.length === 0 && <p className="home-empty">{t("noVideosYet")}</p>}
      {/* Android deletes an app's own folder with the app: say so (exports are safe in Movies). */}
      {isAndroid() && !!projects?.length && (
        <p className="panel-note" data-testid="home-android-keep">
          {t("androidKeepNote")}
        </p>
      )}

      {voice && <YourVoice onClose={() => setVoice(false)} onError={onError} />}
      {presenter && <YourPresenter onClose={() => setPresenter(false)} onError={onError} />}
      {models && (
        <AiModels
          onClose={() => setModels(false)}
          onError={onError}
          onDevice={() => {
            setModels(false);
            setDevice(true);
          }}
        />
      )}
      {device && (
        <DeviceScreen
          onClose={() => setDevice(false)}
          onError={onError}
          onModels={() => {
            setDevice(false);
            setModels(true);
          }}
        />
      )}
      {stockSettings && <StockSettings onClose={() => setStockSettings(false)} onError={onError} />}
      {devices && <YourDevices onClose={() => setDevices(false)} onError={onError} />}
      {elsewhere && <OpenElsewhere name={elsewhere.name} onOpen={elsewhere.go} onCancel={() => setElsewhere(null)} />}
      {prompter && (
        <Prompter onClose={() => setPrompter(false)} onOpen={(snap) => onOpen(snap)} onError={onError} onSaved={(path, format) => setRecording({ path, format })} />
      )}
      {adMaker && <AdMaker onClose={() => setAdMaker(false)} onOpen={(snap) => onOpen(snap)} onError={onError} />}
      {series && (
        <SeriesPanel
          onClose={() => setSeries(false)}
          onOpen={(snap) => {
            setSeries(false);
            onOpen(snap);
          }}
          onError={onError}
        />
      )}
      {noFilming && (
        <NoFilming
          onClose={() => setNoFilming(false)}
          onOpen={(snap) => onOpen(snap)}
          onError={onError}
          onIdea={() => {
            setNoFilming(false);
            setIdeaTopic(undefined);
            setIdeaMaker(true);
          }}
          onStage3d={(format) => {
            setNoFilming(false);
            api
              .createProject(format, t("untitled"))
              .then((snap) => onOpen(snap, 0, "stage3d"), onError);
          }}
        />
      )}
      {ideaMaker && <IdeaMaker topic={ideaTopic} onClose={() => setIdeaMaker(false)} onOpen={(snap) => onOpen(snap)} onError={onError} />}
      {branding && (
        <div className="modal-backdrop" onClick={() => setBranding(null)}>
          <div className="modal brand-modal" onClick={(e) => e.stopPropagation()} data-testid="brand-modal">
            <div className="modal-title">{t("yourBrand")}</div>
            <p className="panel-note">{t("brandIntro")}</p>
            <BrandProfiles brand={branding} apply={false} onBrand={(b) => setBranding(b)} onError={onError} />
            <BrandForm brand={branding} onChange={saveBrand} showToggle={false} />
            <div className="modal-row">
              <span className="panel-note">{t("brandSaved")}</span>
              <button className="primary" onClick={() => setBranding(null)} data-testid="brand-done">
                {t("close")}
              </button>
            </div>
          </div>
        </div>
      )}

      {picking && (
        <div className="modal-backdrop" onClick={() => setPicking(false)}>
          <div className="modal format-picker" onClick={(e) => e.stopPropagation()}>
            <div className="modal-title">{t("whatMaking")}</div>
            <div className="field-label">{t("startFromLook")}</div>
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
            <div className="field-label">{t("orBlank")}</div>
            <div className="formats formats-small">
              <FormatCard shape="vertical" title={t("vertical")} hint={t("verticalHint")} onPick={create} />
              <FormatCard shape="landscape" title={t("landscape")} hint={t("landscapeHint")} onPick={create} />
              <FormatCard shape="square" title={t("square")} hint={t("squareHint")} onPick={create} />
            </div>
            <button className="ghost" onClick={() => setPicking(false)}>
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

function Thumbnail({ project }: { project: ProjectSummary }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const portrait = project.height > project.width;
  useEffect(() => {
    if (project.clips === 0) return;
    let alive = true;
    api
      .projectThumbnail(project.path, 320, 320)
      .then((img) => {
        const c = ref.current;
        if (!alive || !c) return;
        c.width = img.width;
        c.height = img.height;
        c.getContext("2d")?.putImageData(img, 0, 0);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [project.path, project.modified, project.clips]);
  return (
    <span className="thumb">
      <canvas ref={ref} className={portrait ? "thumb-portrait" : "thumb-wide"} />
    </span>
  );
}

/** Home's settings: things set up once (brand, AI, devices) wait behind one
 * button, so the home screen leads with making a video (docs/UX.md rule 13). */
function SettingsMenu(p: { synced: number; items: { id: string; label: string; go: () => void; badge?: number }[] }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLSpanElement>(null);
  useDismiss(open, box, () => setOpen(false));
  return (
    <span className="volume settings-menu" ref={box}>
      <button className="soft" onClick={() => setOpen((o) => !o)} aria-expanded={open} aria-haspopup="menu" data-testid="home-settings">
        {t("settings")}
        {p.synced > 0 && <span className="sync-count" aria-label={t("syncCount", { n: p.synced + 1 })}>{p.synced + 1}</span>}
      </button>
      {open && (
        <div className="volume-pop more-pop settings-pop" role="menu" data-testid="settings-pop">
          {p.items.map((x) => (
            <button
              key={x.id}
              role="menuitem"
              className="more-item"
              onClick={() => {
                setOpen(false);
                x.go();
              }}
              data-testid={x.id}
            >
              <span>{x.label}</span>
              {x.badge ? <span className="sync-count">{x.badge}</span> : null}
            </button>
          ))}
        </div>
      )}
    </span>
  );
}
