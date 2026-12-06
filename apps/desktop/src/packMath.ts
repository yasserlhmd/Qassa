// Post pack: the posting time the reminder starts at, the time zone the
// calendar file names, and the hashtags typed in one line. Pure.

/** The next 6 pm at least an hour away, local time. */
export function defaultPostTime(now: Date): Date {
  const at = new Date(now);
  at.setHours(18, 0, 0, 0);
  if (at.getTime() - now.getTime() < 3_600_000) at.setDate(at.getDate() + 1);
  return at;
}

const pad = (n: number) => String(n).padStart(2, "0");

/** "2026-12-06T18:00", what a datetime-local box shows. */
export function toLocalInput(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** The time in a datetime-local box, or null when it is not a time. */
export function fromLocalInput(text: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(text);
  if (!m) return null;
  const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]), Number(m[4]), Number(m[5]));
  return Number.isNaN(d.getTime()) ? null : d;
}

/** The computer's time zone and its offset from UTC at `at`, for the calendar file. */
export function zoneAt(at: Date, tzid?: string): { tzid: string | null; offsetMinutes: number } {
  let zone: string | null = tzid ?? null;
  if (zone === null) {
    try {
      zone = Intl.DateTimeFormat().resolvedOptions().timeZone ?? null;
    } catch {
      zone = null;
    }
  }
  return { tzid: zone, offsetMinutes: -at.getTimezoneOffset() };
}

/** Hashtags from one line: "#a b, #c" gives ["a", "b", "c"], each once. */
export function parseTags(text: string): string[] {
  const out: string[] = [];
  for (const raw of text.split(/[\s,،]+/u)) {
    const tag = raw.replace(/^#+/, "").trim();
    if (tag && !out.some((t) => t.toLowerCase() === tag.toLowerCase())) out.push(tag);
  }
  return out;
}

/** The app the export was for ("Where is it going?"), as a post pack
 * platform: its caption is the one shown first. "any" shows TikTok's. */
export function mainPlatform(whereTo: string): "tikTok" | "reels" | "shorts" | "youTube" {
  switch (whereTo) {
    case "reels":
      return "reels";
    case "shorts":
      return "shorts";
    case "youtube":
      return "youTube";
    default:
      return "tikTok";
  }
}
