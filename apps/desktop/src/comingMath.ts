// "Coming up": content moments (Eid, national days, Black Friday…) a creator
// can plan a video for. Everything is worked out on this computer: fixed
// Gregorian days, a few rules ("fourth Thursday of November"), and Hijri
// dates from the arithmetic (tabular) Islamic calendar. The real Hijri date
// depends on the moon being seen, so those are always shown as expected,
// and may be a day off. Pure: no storage, no clock.

/** Days since 1970-01-01 (a calendar day, no time zone). */
export type Day = number;

export type Region =
  | "sa" | "ae" | "kw" | "qa" | "bh" | "om" | "eg" | "jo" | "iq" | "lb" | "ma" | "dz" | "tn" | "arab"
  | "us" | "gb" | "world";

/** In the order the region list shows them. */
export const REGIONS: Region[] = ["sa", "ae", "kw", "qa", "bh", "om", "eg", "jo", "iq", "lb", "ma", "dz", "tn", "arab", "us", "gb", "world"];
const ARAB: ReadonlySet<Region> = new Set(["sa", "ae", "kw", "qa", "bh", "om", "eg", "jo", "iq", "lb", "ma", "dz", "tn", "arab"]);
const GULF: ReadonlySet<Region> = new Set(["sa", "ae", "kw", "qa", "bh", "om"]);

export type Group = "islamic" | "national" | "world" | "shopping";
export const GROUPS: Group[] = ["islamic", "national", "world", "shopping"];

export interface ComingPrefs {
  region: Region;
  groups: Record<Group, boolean>;
  /** The Prophet's birthday: not marked everywhere, so off unless asked for. */
  mawlid: boolean;
}

export interface Moment {
  /** Stable name, such as "eidFitr"; the interface text is `moment_<id>`. */
  id: string;
  day: Day;
  group: Group;
  /** A Hijri date: depends on the moon sighting. */
  expected?: boolean;
  /** Only roughly this day (school starts differ by city and year). */
  approx?: boolean;
}

// ---- Days ----

export const dayOf = (y: number, m: number, d: number): Day => Math.round(Date.UTC(y, m - 1, d) / 86_400_000);

/** Year, month (1-12), day of month. */
export function civil(day: Day): [number, number, number] {
  const d = new Date(day * 86_400_000);
  return [d.getUTCFullYear(), d.getUTCMonth() + 1, d.getUTCDate()];
}

/** 0 = Sunday … 6 = Saturday. */
const weekday = (day: Day) => new Date(day * 86_400_000).getUTCDay();

/** Today on this computer's calendar. */
export const localDay = (now: Date): Day => dayOf(now.getFullYear(), now.getMonth() + 1, now.getDate());

/** "2030-01-20" as a day, or null. */
export function parseDay(text: unknown): Day | null {
  if (typeof text !== "string") return null;
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text);
  if (!m) return null;
  const day = dayOf(Number(m[1]), Number(m[2]), Number(m[3]));
  const [y, mo, d] = civil(day);
  return y === Number(m[1]) && mo === Number(m[2]) && d === Number(m[3]) ? day : null;
}

/** The `n`th `wd` (0 = Sunday) of a month; n = -1 for the last. */
export function nthWeekday(y: number, m: number, wd: number, n: number): Day {
  if (n < 0) {
    const last = dayOf(y, m + 1, 0);
    return last - ((weekday(last) - wd + 7) % 7);
  }
  const first = dayOf(y, m, 1);
  return first + ((wd - weekday(first) + 7) % 7) + (n - 1) * 7;
}

/** Easter Sunday (Gregorian), by the anonymous Gregorian algorithm. */
export function easter(y: number): Day {
  const a = y % 19;
  const b = Math.floor(y / 100);
  const c = y % 100;
  const d = Math.floor(b / 4);
  const e = b % 4;
  const f = Math.floor((b + 8) / 25);
  const g = Math.floor((b - f + 1) / 3);
  const h = (19 * a + b - d - g + 15) % 30;
  const i = Math.floor(c / 4);
  const k = c % 4;
  const l = (32 + 2 * e + 2 * i - h - k) % 7;
  const m = Math.floor((a + 11 * h + 22 * l) / 451);
  const month = Math.floor((h + l - 7 * m + 114) / 31);
  const day = ((h + l - 7 * m + 114) % 31) + 1;
  return dayOf(y, month, day);
}

// ---- Hijri ----

/** Julian day number of 1 Muharram 1 AH (16 July 622, Julian calendar), less one. */
const HIJRI_EPOCH = 1_948_439;
/** Julian day number of 1970-01-01. */
const UNIX_JDN = 2_440_588;

/** The Gregorian day of a Hijri date, by the tabular calendar: months of
 * 30 and 29 days in turn, and 11 leap years in each 30. Expected only:
 * the real date can be a day either side. */
export function hijriToDay(y: number, m: number, d: number): Day {
  const jdn = d + Math.ceil(29.5 * (m - 1)) + (y - 1) * 354 + Math.floor((3 + 11 * y) / 30) + HIJRI_EPOCH;
  return jdn - UNIX_JDN;
}

/** The Hijri date of a day, by the same calendar. */
export function dayToHijri(day: Day): [number, number, number] {
  const jdn = day + UNIX_JDN;
  let y = Math.floor((30 * (jdn - HIJRI_EPOCH) + 10_646) / 10_631);
  while (hijriToDay(y + 1, 1, 1) <= day) y++;
  while (hijriToDay(y, 1, 1) > day) y--;
  let m = 12;
  while (m > 1 && hijriToDay(y, m, 1) > day) m--;
  return [y, m, day - hijriToDay(y, m, 1) + 1];
}

const HIJRI_MOMENTS: { id: string; m: number; d: number }[] = [
  { id: "islamicNewYear", m: 1, d: 1 },
  { id: "ashura", m: 1, d: 10 },
  { id: "mawlid", m: 3, d: 12 },
  { id: "ramadan", m: 9, d: 1 },
  { id: "lastTen", m: 9, d: 21 },
  { id: "eidFitr", m: 10, d: 1 },
  { id: "arafah", m: 12, d: 9 },
  { id: "eidAdha", m: 12, d: 10 },
];

// ---- Gregorian ----

/** Each region's national days, as [id, month, day]. */
function nationalDays(region: Region, y: number): [string, number, number][] {
  switch (region) {
    case "kw":
      return [["kwNational", 2, 25]];
    case "sa":
      return [["saFounding", 2, 22], ["saNational", 9, 23]];
    case "ae":
      return [["aeNational", 12, 2]];
    case "qa":
      return [["qaNational", 12, 18]];
    case "bh":
      return [["bhNational", 12, 16]];
    case "om":
      // Royal Decree 88/2024: 20 November from 2025 (18 November before).
      return [["omNational", 11, y >= 2025 ? 20 : 18]];
    case "eg":
      return [["egRevolution", 7, 23]];
    case "jo":
      return [["joIndependence", 5, 25]];
    case "iq":
      return [["iqNational", 10, 3]];
    case "lb":
      return [["lbIndependence", 11, 22]];
    case "ma":
      return [["maThrone", 7, 30]];
    case "dz":
      return [["dzIndependence", 7, 5], ["dzRevolution", 11, 1]];
    case "tn":
      return [["tnIndependence", 3, 20]];
    case "us":
      return [["usIndependence", 7, 4]];
    default:
      return [];
  }
}

function mothersDay(region: Region, y: number): Day {
  if (ARAB.has(region)) return dayOf(y, 3, 21);
  if (region === "gb") return easter(y) - 21; // Mothering Sunday
  return nthWeekday(y, 5, 0, 2); // second Sunday of May
}

function gregorianMoments(region: Region, y: number): Moment[] {
  const out: Moment[] = [
    { id: "newYear", day: dayOf(y, 1, 1), group: "world" },
    { id: "valentine", day: dayOf(y, 2, 14), group: "world" },
    { id: "mothersDay", day: mothersDay(region, y), group: "world" },
    { id: "earthDay", day: dayOf(y, 4, 22), group: "world" },
    { id: "teachersDay", day: dayOf(y, 10, 5), group: "world" },
    { id: "christmas", day: dayOf(y, 12, 25), group: "world" },
    // The day after the fourth Thursday of November.
    { id: "blackFriday", day: nthWeekday(y, 11, 4, 4) + 1, group: "shopping" },
    { id: "backToSchool", day: GULF.has(region) ? dayOf(y, 8, 23) : dayOf(y, 9, 1), group: "shopping", approx: true },
  ];
  for (const [id, m, d] of nationalDays(region, y)) out.push({ id, day: dayOf(y, m, d), group: "national" });
  return out;
}

// ---- The list ----

/** Every moment for the region from `today` on, for about a year, soonest
 * first (ties keep a fixed order, so the list never shuffles). */
export function allMoments(region: Region, today: Day, horizon = 370): Moment[] {
  const [gy] = civil(today);
  const [hy] = dayToHijri(today);
  const out: Moment[] = [];
  for (const y of [gy, gy + 1]) out.push(...gregorianMoments(region, y));
  for (const y of [hy, hy + 1, hy + 2]) {
    for (const h of HIJRI_MOMENTS) out.push({ id: h.id, day: hijriToDay(y, h.m, h.d), group: "islamic", expected: true });
  }
  return out.filter((x) => x.day >= today && x.day <= today + horizon).sort((a, b) => a.day - b.day || a.id.localeCompare(b.id));
}

/** The next `count` moments the person wants to see. */
export function upcoming(prefs: ComingPrefs, today: Day, count = 4): Moment[] {
  return allMoments(prefs.region, today)
    .filter((x) => prefs.groups[x.group] && (x.id !== "mawlid" || prefs.mawlid))
    .slice(0, count);
}

export const daysLeft = (m: Moment, today: Day): number => m.day - today;

/** Every moment id, for checking each has words in both languages. */
export function momentIds(): string[] {
  const ids = new Set<string>(HIJRI_MOMENTS.map((h) => h.id));
  for (const r of REGIONS) for (const x of gregorianMoments(r, 2030)) ids.add(x.id);
  return [...ids];
}

// ---- Region and settings ----

const ZONES: Record<string, Region> = {
  "Asia/Riyadh": "sa", "Asia/Dubai": "ae", "Asia/Kuwait": "kw", "Asia/Qatar": "qa", "Asia/Bahrain": "bh", "Asia/Muscat": "om",
  "Africa/Cairo": "eg", "Asia/Amman": "jo", "Asia/Baghdad": "iq", "Asia/Beirut": "lb", "Africa/Casablanca": "ma",
  "Africa/Algiers": "dz", "Africa/Tunis": "tn", "Europe/London": "gb",
};

/** A first guess from the language tags ("ar-KW") and time zone; then the
 * app's language: Arabic gives "another Arab country", English the world. */
export function guessRegion(lang: string, tags: readonly string[], zone: string | null): Region {
  for (const tag of tags) {
    const code = tag.split(/[-_]/)[1]?.toLowerCase();
    if (code === "uk") return "gb";
    if (code && (REGIONS as string[]).includes(code) && code !== "arab" && code !== "world") return code as Region;
  }
  if (zone && ZONES[zone]) return ZONES[zone];
  if (zone?.startsWith("America/") && tags.some((t) => t.toLowerCase().startsWith("en"))) return "us";
  return lang === "ar" ? "arab" : "world";
}

export const defaultPrefs = (region: Region): ComingPrefs => ({
  region,
  groups: { islamic: true, national: true, world: true, shopping: true },
  mawlid: false,
});

/** Saved settings back, or the defaults for anything missing or wrong. */
export function readPrefs(saved: string | null, fallback: Region): ComingPrefs {
  const base = defaultPrefs(fallback);
  if (!saved) return base;
  try {
    const p = JSON.parse(saved) as Partial<ComingPrefs>;
    const region = (REGIONS as unknown[]).includes(p.region) ? (p.region as Region) : fallback;
    const groups = { ...base.groups };
    for (const g of GROUPS) if (typeof p.groups?.[g] === "boolean") groups[g] = p.groups[g];
    return { region, groups, mawlid: p.mawlid === true };
  } catch {
    return base;
  }
}

// ---- Reminder ----

/** When the calendar should remind: 10 am a week before, else three days or
 * one day before, else 9 am on the day, always at least an hour from now. */
export function reminderAt(m: Moment, now: Date): Date {
  const [y, mo, d] = civil(m.day);
  const soonest = now.getTime() + 3_600_000;
  for (const [back, hour] of [[7, 10], [3, 10], [1, 10], [0, 9]]) {
    const at = new Date(y, mo - 1, d - back, hour, 0, 0, 0);
    if (at.getTime() >= soonest) return at;
  }
  const at = new Date(soonest);
  at.setSeconds(0, 0);
  return at;
}
