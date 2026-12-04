import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type PostKitDone, type PostKitView } from "../api";
import { useT } from "../i18n";
import { chaptersWork, joinKit } from "../postKitMath";

type Job = { stage: "download" | "think"; progress: number };

/** The post kit: a title, a description, chapters and hashtags to paste under the video. */
export function PostKit(p: { onError: (e: unknown) => void; onClose: () => void }) {
  const t = useT();
  // The window asks once; the parent's handlers may change on each render.
  const handlers = useRef(p);
  handlers.current = p;
  const onError = (e: unknown) => handlers.current.onError(e);
  const onClose = () => handlers.current.onClose();
  const [kit, setKit] = useState<PostKitView | null>(null);
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [chapters, setChapters] = useState("");
  const [hashtags, setHashtags] = useState("");
  const [job, setJob] = useState<Job | null>(null);
  const [copied, setCopied] = useState<string | null>(null);

  function show(k: PostKitView) {
    setKit(k);
    setTitle(k.title);
    setDescription(k.description);
    setChapters(k.chapterText);
    setHashtags(k.hashtagText);
  }

  useEffect(() => {
    api.postKit(false).then((k) => k && show(k), (e) => {
      handlers.current.onError(e);
      handlers.current.onClose();
    });
  }, []);

  useEffect(() => {
    const unP = listen<Job>("postkit-progress", (e) => setJob(e.payload));
    const unD = listen<PostKitDone>("postkit-done", (e) => {
      setJob(null);
      if (e.payload.error) handlers.current.onError(e.payload.error);
      else if (e.payload.kit) show(e.payload.kit);
    });
    return () => {
      unP.then((f) => f());
      unD.then((f) => f());
    };
  }, []);

  async function smart() {
    setJob({ stage: "think", progress: 0 });
    try {
      await api.postKit(true);
    } catch (e) {
      setJob(null);
      onError(e);
    }
  }

  function copy(what: string, text: string) {
    navigator.clipboard?.writeText(text).then(
      () => {
        setCopied(what);
        setTimeout(() => setCopied((c) => (c === what ? null : c)), 1500);
      },
      () => {},
    );
  }

  const busy = job !== null;
  const copyButton = (what: string, text: string) => (
    <button className="soft small" onClick={() => copy(what, text)} disabled={!text.trim()} data-testid={`postkit-copy-${what}`}>
      {copied === what ? t("postKitCopied") : t("postKitCopy")}
    </button>
  );

  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && !busy && onClose()}>
      <div className="modal postkit-modal" role="dialog" aria-label={t("postKit")} data-testid="postkit-modal">
        <h2>{t("postKit")}</h2>
        <p className="panel-note">{t(kit?.by === "ai" ? "postKitByAi" : "postKitNote")}</p>
        {kit && (
          <>
            <div className="postkit-head">
              <span className="field-label">{t("postKitTitle")}</span>
              {copyButton("title", title)}
            </div>
            <input dir="auto" value={title} onChange={(e) => setTitle(e.target.value)} disabled={busy} data-testid="postkit-title" />
            <div className="postkit-head">
              <span className="field-label">{t("postKitDescription")}</span>
              {copyButton("description", description)}
            </div>
            <textarea dir="auto" rows={4} value={description} onChange={(e) => setDescription(e.target.value)} disabled={busy} data-testid="postkit-description" />
            <div className="postkit-head">
              <span className="field-label">{t("postKitChapters")}</span>
              {chapters.trim() && copyButton("chapters", chapters)}
            </div>
            {kit.chapters.length > 0 || chapters.trim() ? (
              <textarea dir="auto" rows={Math.min(8, Math.max(3, chapters.split("\n").length))} value={chapters} onChange={(e) => setChapters(e.target.value)} disabled={busy} data-testid="postkit-chapters" />
            ) : (
              <p className="panel-note" data-testid="postkit-no-chapters">{t("postKitNoChapters")}</p>
            )}
            {chapters.trim() && !chaptersWork(chapters) && <p className="panel-note warn">{t("postKitChaptersBroken")}</p>}
            <div className="postkit-head">
              <span className="field-label">{t("postKitHashtags")}</span>
              {copyButton("hashtags", hashtags)}
            </div>
            <input dir="auto" value={hashtags} onChange={(e) => setHashtags(e.target.value)} disabled={busy} data-testid="postkit-hashtags" />
          </>
        )}
        {job && (
          <>
            <div className="progress" aria-hidden>
              <div className="progress-bar" style={{ width: `${Math.round(job.progress * 100)}%` }} />
            </div>
            <p className="panel-note" data-testid="postkit-progress">
              {job.stage === "download" ? t("postKitDownloading", { n: Math.round(job.progress * 100) }) : t("postKitThinking")}
            </p>
          </>
        )}
        <div className="modal-row">
          <button className="ghost" onClick={() => (busy ? api.cancelPostKit().catch(onError) : onClose())}>
            {t(busy ? "cancel" : "close")}
          </button>
          <button onClick={smart} disabled={busy || !kit} data-testid="postkit-ai">
            {t("postKitAi")}
          </button>
          <button className="primary" onClick={() => copy("all", joinKit({ description, chapters, hashtags }))} disabled={busy || !kit} data-testid="postkit-copy-all">
            {copied === "all" ? t("postKitCopied") : t("postKitCopyAll")}
          </button>
        </div>
      </div>
    </div>
  );
}
