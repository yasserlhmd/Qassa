import { describe, expect, it } from "vitest";
import {
  allMoments, civil, dayOf, dayToHijri, daysLeft, defaultPrefs, easter, guessRegion, hijriToDay, localDay, momentIds,
  nthWeekday, parseDay, readPrefs, reminderAt, upcoming, type Day,
} from "../comingMath";
import { translate, type Key } from "../i18n";

/** Within a day of the date announced after the moon was seen. */
function near(day: Day, y: number, m: number, d: number) {
  expect(Math.abs(day - dayOf(y, m, d)), `${civil(day).join("-")} vs ${y}-${m}-${d}`).toBeLessThanOrEqual(1);
}

describe("coming up", () => {
  it("finds the Hijri dates announced in recent years, a day either side", () => {
    near(hijriToDay(1445, 9, 1), 2024, 3, 11); // Ramadan 1445
    near(hijriToDay(1445, 10, 1), 2024, 4, 10); // Eid al-Fitr 1445
    near(hijriToDay(1446, 9, 1), 2025, 3, 1); // Ramadan 1446
    near(hijriToDay(1446, 12, 10), 2025, 6, 6); // Eid al-Adha 1446
    near(hijriToDay(1447, 9, 1), 2026, 2, 18); // Ramadan 1447
    near(hijriToDay(1447, 10, 1), 2026, 3, 20); // Eid al-Fitr 1447
    near(hijriToDay(1447, 12, 9), 2026, 5, 26); // Day of Arafah 1447
    near(hijriToDay(1447, 12, 10), 2026, 5, 27); // Eid al-Adha 1447
    near(hijriToDay(1448, 1, 1), 2026, 6, 16); // Islamic New Year 1448
    near(hijriToDay(1448, 9, 1), 2027, 2, 8); // Ramadan 1448
  });

  it("goes from a day to its Hijri date and back", () => {
    expect(dayToHijri(dayOf(2026, 2, 18))).toEqual([1447, 9, 1]);
    for (let day = dayOf(2020, 1, 1); day < dayOf(2040, 1, 1); day += 17) {
      const [y, m, d] = dayToHijri(day);
      expect(d).toBeGreaterThanOrEqual(1);
      expect(d).toBeLessThanOrEqual(30);
      expect(hijriToDay(y, m, d)).toBe(day);
    }
  });

  it("works out the moving days", () => {
    expect(civil(nthWeekday(2026, 11, 4, 4) + 1)).toEqual([2026, 11, 27]); // Black Friday
    expect(civil(nthWeekday(2030, 11, 4, 4) + 1)).toEqual([2030, 11, 29]);
    expect(civil(nthWeekday(2026, 5, 0, 2))).toEqual([2026, 5, 10]); // US Mother's Day
    expect(civil(nthWeekday(2026, 5, 1, -1))).toEqual([2026, 5, 25]); // last Monday of May
    expect(civil(easter(2026))).toEqual([2026, 4, 5]);
    expect(civil(easter(2027))).toEqual([2027, 3, 28]);
  });

  it("lists moments soonest first, from today on, with the days left", () => {
    const today = dayOf(2030, 1, 20);
    const list = upcoming(defaultPrefs("kw"), today);
    expect(list.map((m) => m.id)).toEqual(["lastTen", "eidFitr", "valentine", "kwNational"]);
    expect(list.map((m) => daysLeft(m, today))).toEqual([6, 16, 25, 36]);
    expect(list[0].expected).toBe(true);
    expect(list[2].expected).toBeUndefined();
    const all = allMoments("sa", dayOf(2026, 12, 5));
    expect(all.every((m, i) => i === 0 || all[i - 1].day <= m.day)).toBe(true);
    expect(all[0].id).toBe("christmas");
    // A moment today counts, with 0 days left.
    const eve = upcoming(defaultPrefs("world"), dayOf(2026, 12, 25), 1)[0];
    expect([eve.id, daysLeft(eve, dayOf(2026, 12, 25))]).toEqual(["christmas", 0]);
  });

  it("shows each country its own days, and only the groups asked for", () => {
    const today = dayOf(2026, 1, 1);
    const ids = (r: Parameters<typeof allMoments>[0]) => allMoments(r, today).map((m) => m.id);
    expect(ids("kw")).toContain("kwNational");
    expect(ids("kw")).not.toContain("saNational");
    expect(ids("sa")).toEqual(expect.arrayContaining(["saFounding", "saNational"]));
    expect(ids("world").some((id) => /National|Independence/.test(id))).toBe(false);
    const om = allMoments("om", today).find((m) => m.id === "omNational");
    expect(om && civil(om.day)).toEqual([2026, 11, 20]);
    // Mother's Day: 21 March in Arab countries, May in the US, Lent in the UK.
    const mothers = (r: Parameters<typeof allMoments>[0]) => civil(allMoments(r, today).find((m) => m.id === "mothersDay")!.day);
    expect(mothers("eg")).toEqual([2026, 3, 21]);
    expect(mothers("us")).toEqual([2026, 5, 10]);
    expect(mothers("gb")).toEqual([2026, 3, 15]);
    const prefs = { ...defaultPrefs("kw"), groups: { islamic: false, national: true, world: false, shopping: false } };
    expect(upcoming(prefs, dayOf(2030, 1, 20)).map((m) => m.id)).toEqual(["kwNational"]);
    // The Prophet's birthday only when asked for.
    const islamic = { ...defaultPrefs("eg"), groups: { islamic: true, national: false, world: false, shopping: false } };
    expect(upcoming(islamic, today, 20).some((m) => m.id === "mawlid")).toBe(false);
    expect(upcoming({ ...islamic, mawlid: true }, today, 20).some((m) => m.id === "mawlid")).toBe(true);
  });

  it("guesses the country, and reads saved settings safely", () => {
    expect(guessRegion("ar", ["ar-KW", "ar"], null)).toBe("kw");
    expect(guessRegion("en", ["en-GB"], "Asia/Dubai")).toBe("gb");
    expect(guessRegion("en", ["en"], "Asia/Riyadh")).toBe("sa");
    expect(guessRegion("en", ["en"], "America/Chicago")).toBe("us");
    expect(guessRegion("ar", ["ar"], "Europe/Berlin")).toBe("arab");
    expect(guessRegion("en", ["en"], null)).toBe("world");
    expect(readPrefs(null, "qa")).toEqual(defaultPrefs("qa"));
    expect(readPrefs("{broken", "qa")).toEqual(defaultPrefs("qa"));
    expect(readPrefs(JSON.stringify({ region: "mars", groups: { world: false, islamic: "yes" }, mawlid: true }), "qa")).toEqual({
      region: "qa",
      groups: { islamic: true, national: true, world: false, shopping: true },
      mawlid: true,
    });
  });

  it("reminds a week before, or as soon as makes sense", () => {
    const m = { id: "eidFitr", day: dayOf(2030, 2, 5), group: "islamic" as const };
    expect(reminderAt(m, new Date(2030, 0, 20, 12)).getTime()).toBe(new Date(2030, 0, 29, 10).getTime());
    expect(reminderAt(m, new Date(2030, 1, 1, 12)).getTime()).toBe(new Date(2030, 1, 2, 10).getTime());
    expect(reminderAt(m, new Date(2030, 1, 4, 12)).getTime()).toBe(new Date(2030, 1, 5, 9).getTime());
    expect(reminderAt(m, new Date(2030, 1, 5, 12, 30)).getTime()).toBe(new Date(2030, 1, 5, 13, 30).getTime());
  });

  it("reads days and has words for every moment in both languages", () => {
    expect(parseDay("2030-01-20")).toBe(dayOf(2030, 1, 20));
    expect(parseDay("2030-02-30")).toBeNull();
    expect(parseDay(undefined)).toBeNull();
    expect(localDay(new Date(2030, 0, 20, 23, 59))).toBe(dayOf(2030, 1, 20));
    for (const id of momentIds()) {
      const key = `moment_${id}` as Key;
      expect(translate("en", key), id).not.toBe(key);
      expect(translate("ar", key), id).not.toBe(translate("en", key));
    }
  });
});
