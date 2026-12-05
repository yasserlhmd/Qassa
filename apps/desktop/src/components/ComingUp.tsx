import { isPhone } from "../platform";
import { useMemo, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { comingApi } from "../api";
import { useLang, useT, type Key } from "../i18n";
import { zoneAt } from "../packMath";
import {
  GROUPS, REGIONS, daysLeft, guessRegion, localDay, parseDay, readPrefs, reminderAt, upcoming,
  type ComingPrefs, type Day, type Moment,
} from "../comingMath";
import { MoreOptions } from "./MoreOptions";
import "../comingUp.css";

const STORE = "qassa.coming";

/** Today, or the day end-to-end tests pick (`window.__qassaToday = "2030-01-20"`). */
function today(): { day: Day; now: Date } {
  const fake = parseDay((window as { __qassaToday?: string }).__qassaToday);
  if (fake === null) return { day: localDay(new Date()), now: new Date() };
  const d = new Date(fake * 86_400_000);
  return { day: fake, now: new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), 12) };
}

function firstRegion(lang: string) {
  let zone: string | null = null;
  try {
    zone = Intl.DateTimeFormat().resolvedOptions().timeZone ?? null;
  } catch {
    zone = null;
  }
  return guessRegion(lang, navigator.languages ?? [navigator.language], zone);
}

function loadPrefs(lang: string): ComingPrefs {
  let saved: string | null = null;
  try {
    saved = localStorage.getItem(STORE);
  } catch {
    /* storage unavailable */
  }
  return readPrefs(saved, firstRegion(lang));
}

/** Opens the folder (end-to-end tests turn this off). */
function reveal(file: string) {
  // A phone has no folders to show: the file stays in the Qassa folder.
  if ((window as { __qassaNoOpen?: boolean }).__qassaNoOpen || isPhone()) return Promise.resolve();
  return revealItemInDir(file);
}

const nameKey = (m: Moment) => `moment_${m.id}` as Key;

/** "Coming up" on Home: the next few days people post about (Eid, national
 * days, Black Friday…), each with "Make a video for this" and "Remind me".
 * Worked out on this computer; the country and kinds of days wait in More
 * options. */
export function ComingUp(p: { onMake: (topic: string) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const { lang } = useLang();
  const [prefs, setPrefs] = useState(() => loadPrefs(lang));
  const [{ day, now }] = useState(today);
  const [reminded, setReminded] = useState<string | null>(null);
  const moments = useMemo(() => upcoming(prefs, day), [prefs, day]);
  const dateText = useMemo(
    () => new Intl.DateTimeFormat(lang === "ar" ? "ar-u-nu-latn" : "en", { day: "numeric", month: "short", timeZone: "UTC" }),
    [lang],
  );

  function save(next: ComingPrefs) {
    setPrefs(next);
    try {
      localStorage.setItem(STORE, JSON.stringify(next));
    } catch {
      /* storage unavailable */
    }
  }

  function left(m: Moment) {
    const n = daysLeft(m, day);
    return n === 0 ? t("comingToday") : n === 1 ? t("comingTomorrow") : t("comingInDays", { n });
  }

  async function remind(m: Moment) {
    const name = t(nameKey(m));
    const at = reminderAt(m, now);
    const zone = zoneAt(at);
    const date = dateText.format(new Date(m.day * 86_400_000));
    const on = t("comingReminderOn", { name, date: m.expected ? `${date} (${t("comingExpected")})` : date });
    try {
      const path = await comingApi.remind({
        name,
        title: t("comingReminderTitle", { name }),
        description: m.expected ? `${on} ${t("comingExpectedHint")}` : on,
        at: Math.floor(at.getTime() / 1000),
        tzid: zone.tzid,
        offsetMinutes: zone.tzid ? zone.offsetMinutes : null,
      });
      setReminded(m.id);
      await reveal(path);
    } catch (e) {
      p.onError(e);
    }
  }

  return (
    <section className="coming" aria-labelledby="coming-title" data-testid="coming-up" data-region={prefs.region}>
      <div className="coming-head">
        <h2 className="coming-title" id="coming-title">
          {t("comingTitle")}
        </h2>
        <span className="panel-note">{t("comingIntro")}</span>
      </div>
      {moments.length === 0 && <p className="panel-note">{t("comingNone")}</p>}
      <div className="coming-row">
        {moments.map((m) => (
          <div key={`${m.id}-${m.day}`} className="coming-card" data-testid="coming-moment" data-moment={m.id}>
            <span className="coming-when">
              <span className="coming-left" data-testid="coming-left">
                {left(m)}
              </span>
              <bdi className="coming-date">{dateText.format(new Date(m.day * 86_400_000))}</bdi>
              {m.expected && (
                <span className="coming-tag" title={t("comingExpectedHint")} data-testid="coming-expected">
                  {t("comingExpected")}
                </span>
              )}
              {m.approx && <span className="coming-tag">{t("comingAbout")}</span>}
            </span>
            <span className="coming-name">{t(nameKey(m))}</span>
            <span className="coming-actions">
              <button className="soft" onClick={() => p.onMake(t("comingTopic", { name: t(nameKey(m)) }))} data-testid="coming-make">
                {t("comingMake")}
              </button>
              <button className="link" onClick={() => remind(m)} data-testid="coming-remind">
                {reminded === m.id ? "✓ " : ""}
                {t("comingRemind")}
              </button>
            </span>
          </div>
        ))}
      </div>
      {reminded && (
        <p className="panel-note" aria-live="polite" data-testid="coming-reminded">
          {t("comingReminded")}
        </p>
      )}
      <MoreOptions id="coming" label="comingMore" hint="comingMoreHint">
        <label className="coming-field">
          <span>{t("comingCountry")}</span>
          <select className="mini-select" value={prefs.region} onChange={(e) => save({ ...prefs, region: e.target.value as ComingPrefs["region"] })} data-testid="coming-region">
            {REGIONS.map((r) => (
              <option key={r} value={r}>
                {t(`region_${r}` as Key)}
              </option>
            ))}
          </select>
        </label>
        <div className="coming-groups">
          {GROUPS.map((g) => (
            <label key={g} className="switch">
              <input type="checkbox" checked={prefs.groups[g]} onChange={(e) => save({ ...prefs, groups: { ...prefs.groups, [g]: e.target.checked } })} data-testid={`coming-group-${g}`} />
              <span>{t(`comingGroup_${g}` as Key)}</span>
            </label>
          ))}
          <label className="switch">
            <input type="checkbox" checked={prefs.mawlid} disabled={!prefs.groups.islamic} onChange={(e) => save({ ...prefs, mawlid: e.target.checked })} data-testid="coming-mawlid" />
            <span>{t("comingMawlid")}</span>
          </label>
        </div>
      </MoreOptions>
    </section>
  );
}
