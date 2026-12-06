import { isPhone } from "../platform";
import { useCallback, useEffect, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { packApi, type PackCaption, type PackPlatform } from "../api";
import { useLang, useT, type Key } from "../i18n";
import { fileName } from "../types";
import { defaultPostTime, fromLocalInput, mainPlatform, parseTags, toLocalInput, zoneAt } from "../packMath";
import { MoreOptions } from "./MoreOptions";

const NAMES: Record<PackPlatform, Key> = { tikTok: "packTikTok", reels: "packReels", shorts: "packShorts", youTube: "packYouTube" };
const BEFORE: { minutes: number; label: Key }[] = [
  { minutes: 0, label: "packAtTime" },
  { minutes: 15, label: "pack15" },
  { minutes: 60, label: "pack60" },
];

/** Opens the folder (end-to-end tests turn this off). */
function openFolder(file: string) {
  // A phone has no folders to show: the file stays in the Qassa folder.
  if ((window as { __qassaNoOpen?: boolean }).__qassaNoOpen || isPhone()) return Promise.resolve();
  return revealItemInDir(file);
}

/** "Make a post pack": a folder with the exported files, a caption per
 * platform, the hashtags and a reminder to post, opened when it is ready.
 * Shown first: the caption for the app the video was exported for and the
 * reminder; the other apps, title, hashtags and files wait in More options. */
export function PostPack(p: { files: string[]; whereTo: string; onClose: () => void; onError: (e: unknown) => void }) {
  const t = useT();
  const { lang } = useLang();
  const { onError: showError } = p;
  const onError = useCallback((e: unknown) => showError(String(e).startsWith("pack:noFiles") ? t("packNoFiles") : e), [showError, t]);
  const [captions, setCaptions] = useState<PackCaption[] | null>(null);
  const [skip, setSkip] = useState<PackPlatform[]>([]);
  const [title, setTitle] = useState("");
  const [tags, setTags] = useState("");
  const [remind, setRemind] = useState(true);
  const [when, setWhen] = useState(() => toLocalInput(defaultPostTime(new Date())));
  const [before, setBefore] = useState(15);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<{ folder: string; files: string[] } | null>(null);

  useEffect(() => {
    packApi.texts().then((x) => {
      setCaptions(x.captions);
      setTitle(x.title);
      setTags(x.hashtags.map((h) => `#${h}`).join(" "));
    }, showError);
  }, [showError]);

  const at = fromLocalInput(when);
  const main = mainPlatform(p.whereTo);
  const editCaption = (platform: PackPlatform, text: string) => setCaptions((all) => all && all.map((x) => (x.platform === platform ? { ...x, text } : x)));

  async function make() {
    if (!captions) return;
    setBusy(true);
    try {
      const zone = at ? zoneAt(at) : null;
      const made = await packApi.make({
        files: p.files,
        title,
        captions: captions.filter((c) => !skip.includes(c.platform)),
        hashtags: parseTags(tags),
        reminder: remind && at ? { at: Math.floor(at.getTime() / 1000), minutesBefore: before, tzid: zone?.tzid ?? null, offsetMinutes: zone?.tzid ? zone.offsetMinutes : null } : null,
        lang,
      });
      setDone(made);
      if (made.files[0]) await openFolder(made.files[0]).catch(onError);
    } catch (e) {
      onError(e);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="modal-backdrop" onClick={p.onClose}>
      <div className="modal postkit-modal post-pack" role="dialog" aria-label={t("packTitle")} onClick={(e) => e.stopPropagation()} data-testid="post-pack">
        <div className="modal-title">{t("packTitle")}</div>
        <p className="panel-note">{t("packIntro")}</p>
        {captions === null && <p className="panel-note">…</p>}
        {captions
          ?.filter((c) => c.platform === main)
          .map((c) => (
            <div key={c.platform} className="pack-caption" data-testid="pack-caption" data-platform={c.platform}>
              <div className="field-label strong">{t("packCaptionFor", { app: t(NAMES[c.platform]) })}</div>
              <textarea dir="auto" rows={3} value={c.text} onChange={(e) => editCaption(c.platform, e.target.value)} aria-label={t(NAMES[c.platform])} />
            </div>
          ))}
        <label className="switch">
          <input type="checkbox" checked={remind} onChange={(e) => setRemind(e.target.checked)} data-testid="pack-remind" />
          <span>{t("packRemind")}</span>
        </label>
        {remind && <input type="datetime-local" dir="ltr" value={when} onChange={(e) => setWhen(e.target.value)} aria-label={t("packWhen")} data-testid="pack-when" />}
        <MoreOptions id="postPack" hint="packMoreHint">
          {captions
            ?.filter((c) => c.platform !== main)
            .map((c) => {
              const on = !skip.includes(c.platform);
              return (
                <div key={c.platform} className="pack-caption" data-testid="pack-caption" data-platform={c.platform}>
                  <label className="switch">
                    <input type="checkbox" checked={on} onChange={() => setSkip((s) => (on ? [...s, c.platform] : s.filter((x) => x !== c.platform)))} />
                    <span className="field-label strong">{t(NAMES[c.platform])}</span>
                  </label>
                  {on && <textarea dir="auto" rows={3} value={c.text} onChange={(e) => editCaption(c.platform, e.target.value)} aria-label={t(NAMES[c.platform])} />}
                </div>
              );
            })}
          <div className="field-label">{t("packYouTubeTitle")}</div>
          <input dir="auto" value={title} maxLength={100} onChange={(e) => setTitle(e.target.value)} data-testid="pack-title" />
          <div className="field-label">{t("packHashtags")}</div>
          <input dir="auto" value={tags} onChange={(e) => setTags(e.target.value)} placeholder="#" data-testid="pack-tags" />
          {remind && (
            <>
              <div className="field-label">{t("packRemindBefore")}</div>
              <div className="chips">
                {BEFORE.map((b) => (
                  <button key={b.minutes} className={`chip${before === b.minutes ? " on" : ""}`} aria-pressed={before === b.minutes} onClick={() => setBefore(b.minutes)}>
                    {t(b.label)}
                  </button>
                ))}
              </div>
              <p className="panel-note">{t("packRemindNote")}</p>
            </>
          )}
          <div className="field-label">{t("packFiles")}</div>
          <ul className="pack-files">
            {p.files.map((f) => (
              <li key={f}>
                <bdi dir="ltr">{fileName(f)}</bdi>
              </li>
            ))}
          </ul>
        </MoreOptions>
        {done && (
          <p className="panel-note ok" data-testid="pack-done">
            {t("packDone", { name: fileName(done.folder) })}{" "}
            <button className="link desktop-only" onClick={() => done.files[0] && openFolder(done.files[0]).catch(onError)}>
              {t("showInFolder")}
            </button>
          </p>
        )}
        <div className="modal-row">
          <button className="ghost" onClick={p.onClose}>
            {t("close")}
          </button>
          <button className="primary" onClick={make} disabled={busy || captions === null || (remind && !at)} data-testid="pack-make">
            {t("packMake")}
          </button>
        </div>
      </div>
    </div>
  );
}
