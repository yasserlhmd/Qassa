import { useEffect, useRef, useState } from "react";
import { api, type ProjectSummary, type VideoFormat } from "../api";
import { LangContext, ago, useT } from "../i18n";
import { useContext } from "react";
import type { Snapshot } from "../types";
import { formatClock } from "../types";
import { PlusIcon } from "./Icons";

interface Props {
  onOpen: (snap: Snapshot) => void;
  onError: (e: unknown) => void;
}

/** The start screen: your videos, newest first, and a big "New video". */
export function Home({ onOpen, onError }: Props) {
  const t = useT();
  const { lang, setLang } = useContext(LangContext);
  const [projects, setProjects] = useState<ProjectSummary[] | null>(null);
  const [picking, setPicking] = useState(false);

  useEffect(() => {
    api.listProjects().then(setProjects).catch((e) => {
      setProjects([]);
      onError(e);
    });
  }, [onError]);

  async function create(format: VideoFormat) {
    try {
      onOpen(await api.createProject(format, t("untitled")));
    } catch (e) {
      onError(e);
    }
  }

  async function open(p: ProjectSummary) {
    try {
      onOpen(await api.openProject(p.path));
    } catch (e) {
      onError(e);
    }
  }

  return (
    <div className="home">
      <header className="home-top">
        <div>
          <div className="brand-big">Sard</div>
          <div className="tagline">{t("appTagline")}</div>
        </div>
        <button className="ghost" onClick={() => setLang(lang === "ar" ? "en" : "ar")}>
          {t("language")}
        </button>
      </header>

      <h2 className="home-title">{t("myVideos")}</h2>
      <div className="project-grid">
        <button className="project-card new-card" onClick={() => setPicking(true)} data-testid="new-video">
          <span className="new-plus">
            <PlusIcon size={36} />
          </span>
          <span className="project-name">{t("newVideo")}</span>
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

      {picking && (
        <div className="modal-backdrop" onClick={() => setPicking(false)}>
          <div className="modal format-picker" onClick={(e) => e.stopPropagation()}>
            <div className="modal-title">{t("whatMaking")}</div>
            <div className="formats">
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
