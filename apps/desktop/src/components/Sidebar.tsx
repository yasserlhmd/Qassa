import { useContext, useEffect, useRef, useState } from "react";
import { api, type FoundVideo, type ProjectSummary } from "../api";
import { useDismiss } from "../hooks";
import { LangContext, ago, useT } from "../i18n";
import { isAndroid, offered } from "../platform";
import { DEFAULT_BRAND, formatClock, type Brand } from "../types";
import { AiModels } from "./AiModels";
import { BrandForm } from "./BrandForm";
import { BrandProfiles } from "./BrandProfiles";
import { DeviceScreen } from "./DeviceScreen";
import { GearIcon, MenuIcon, NewChatIcon } from "./Icons";
import { Logo } from "./Logo";
import { YourPresenter } from "./Presenter";
import { ProjectThumb } from "./ProjectThumb";
import { StockSettings } from "./StockSettings";
import { YourDevices, useSyncStatus } from "./YourDevices";
import { YourVoice } from "./YourVoice";

type Sheet = "voice" | "presenter" | "models" | "stock" | "devices" | "device";

/** The side of the app, on every chat screen: start a new video, find what
 * was said, go back to any video's chat, and the things set up once. */
export function Sidebar(p: {
  open: boolean;
  /** Lies over the page (phones and small windows) instead of beside it. */
  over: boolean;
  projects: ProjectSummary[] | null;
  current: string | null;
  /** Qassa is changing the open video: leaving it now could mix two videos up. */
  locked: boolean;
  onClose: () => void;
  onNew: () => void;
  onOpenVideo: (path: string, at?: number) => void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const { lang, setLang } = useContext(LangContext);
  const { onError } = p;
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const [branding, setBranding] = useState<Brand | null>(null);
  const sync = useSyncStatus();
  const syncedWith = sync?.enabled ? sync.devices.filter((d) => !d.me).length : 0;
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<FoundVideo[] | null>(null);
  const q = query.trim();

  // Search what was said, a moment after typing stops.
  useEffect(() => {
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
  }, [q, onError]);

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

  // Names match as they are typed; what was said comes from the search.
  const shown = (p.projects ?? []).filter((v) => q.length < 2 || v.name.toLowerCase().includes(q.toLowerCase()));
  const busyNote = p.locked ? t("sideBusy") : undefined;

  // A setting opens over the page, not behind the drawer it was picked from.
  const closeDrawer = () => {
    if (p.over) p.onClose();
  };
  const show = (s: NonNullable<typeof sheet>) => {
    closeDrawer();
    setSheet(s);
  };

  return (
    <>
      {p.open && p.over && <div className="side-shade" onClick={p.onClose} aria-hidden />}
      <aside className="side" hidden={!p.open} aria-label={t("sideLabel")} data-over={p.over || undefined} data-testid="sidebar">
        <div className="side-head">
          <Logo size={28} />
          <button className="ghost icon-only" onClick={p.onClose} aria-label={t("sideClose")} title={t("sideClose")} data-testid="side-close">
            <MenuIcon />
          </button>
        </div>
        <button className="side-new" onClick={p.onNew} disabled={p.locked} title={busyNote} data-testid="side-new">
          <NewChatIcon size={18} />
          <span>{t("sideNew")}</span>
        </button>
        <input
          className="side-search"
          type="search"
          dir={query ? "auto" : undefined}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t("searchSaid")}
          aria-label={t("searchSaid")}
          data-testid="library-search"
        />
        <div className="side-list">
          {found && (
            <div className="search-results" data-testid="search-results">
              {found.length === 0 && <p className="home-empty">{t("searchNothing", { q })}</p>}
              {found.map((v) => (
                <div key={v.path} className="search-video">
                  <div className="search-video-name">{v.name}</div>
                  {v.hits.map((h) => (
                    <button key={h.start} className="search-hit" onClick={() => p.onOpenVideo(v.path, h.start)} disabled={p.locked} data-testid="search-hit">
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
          <h2 className="side-title">{t("myVideos")}</h2>
          {shown.map((v) => (
            <button
              key={v.path}
              className={v.path === p.current ? "project-card on" : "project-card"}
              onClick={() => (v.path === p.current ? p.over && p.onClose() : p.onOpenVideo(v.path))}
              disabled={p.locked && v.path !== p.current}
              aria-current={v.path === p.current || undefined}
              title={busyNote ?? v.path}
            >
              <ProjectThumb project={v} size={96} />
              <span className="project-text">
                <span className="project-name" dir="auto">{v.name}</span>
                <span className="project-meta">
                  <bdi dir="ltr">{formatClock(v.duration)}</bdi> · {ago(lang, v.modified)}
                </span>
              </span>
            </button>
          ))}
          {p.projects?.length === 0 && <p className="home-empty">{t("sideEmpty")}</p>}
          {/* Android deletes an app's own folder with the app: say so (exports are safe in Movies). */}
          {isAndroid() && !!p.projects?.length && (
            <p className="panel-note" data-testid="home-android-keep">
              {t("androidKeepNote")}
            </p>
          )}
        </div>
        <div className="side-foot">
          <SettingsMenu
            synced={syncedWith}
            items={[
              { id: "home-brand", label: t("yourBrand"), go: () => { closeDrawer(); openBrand(); } },
              { id: "home-voice", label: t("yourVoice"), go: () => show("voice") },
              { id: "home-presenter", label: t("yourPresenter"), go: () => show("presenter") },
              { id: "home-ai", label: t("aiModels"), go: () => show("models") },
              { id: "home-stock", label: t("stockTitle"), go: () => show("stock") },
              { id: "home-sync", label: t("syncTitle"), go: () => show("devices"), badge: syncedWith > 0 ? syncedWith + 1 : 0 },
              { id: "home-device", label: t("devButton"), go: () => show("device") },
            ].filter((i) => offered(i.id))}
          />
          <button className="ghost" onClick={() => setLang(lang === "ar" ? "en" : "ar")}>
            {t("language")}
          </button>
        </div>
      </aside>

      {sheet === "voice" && <YourVoice onClose={() => setSheet(null)} onError={onError} />}
      {sheet === "presenter" && <YourPresenter onClose={() => setSheet(null)} onError={onError} />}
      {sheet === "models" && <AiModels onClose={() => setSheet(null)} onError={onError} onDevice={() => setSheet("device")} />}
      {sheet === "device" && <DeviceScreen onClose={() => setSheet(null)} onError={onError} onModels={() => setSheet("models")} />}
      {sheet === "stock" && <StockSettings onClose={() => setSheet(null)} onError={onError} />}
      {sheet === "devices" && <YourDevices onClose={() => setSheet(null)} onError={onError} />}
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
    </>
  );
}

/** Things set up once (brand, AI, devices) wait behind one button
 * (docs/UX.md rule 13). */
function SettingsMenu(p: { synced: number; items: { id: string; label: string; go: () => void; badge?: number }[] }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLSpanElement>(null);
  useDismiss(open, box, () => setOpen(false));
  return (
    <span className="volume settings-menu" ref={box}>
      <button className="ghost icon-text" onClick={() => setOpen((o) => !o)} aria-expanded={open} aria-haspopup="menu" data-testid="home-settings">
        <GearIcon size={18} />
        <span>{t("settings")}</span>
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
