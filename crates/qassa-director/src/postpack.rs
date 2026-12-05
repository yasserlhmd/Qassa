//! The post pack: what a creator needs to post a finished video, in one
//! folder. A caption for each platform (from the post kit) and a calendar
//! file (iCalendar, RFC 5545) that reminds them to post at the time they
//! chose. Pure text here; the app writes the folder.

use crate::postkit::PostKit;
use serde::{Deserialize, Serialize};

/// The platforms a caption is written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    TikTok,
    Reels,
    Shorts,
    YouTube,
}

impl Platform {
    pub const ALL: [Platform; 4] = [Platform::TikTok, Platform::Reels, Platform::Shorts, Platform::YouTube];

    /// The platform's name, as people know it (the same in both languages).
    pub fn name(self) -> &'static str {
        match self {
            Platform::TikTok => "TikTok",
            Platform::Reels => "Instagram Reels",
            Platform::Shorts => "YouTube Shorts",
            Platform::YouTube => "YouTube",
        }
    }

    /// Most characters the platform takes in a caption or description.
    pub fn limit(self) -> usize {
        match self {
            Platform::TikTok | Platform::Reels => 2200,
            Platform::Shorts | Platform::YouTube => 5000,
        }
    }

    /// Hashtags worth adding: more than this reads as spam (YouTube even
    /// ignores them all past 15).
    pub fn hashtags(self) -> usize {
        match self {
            Platform::TikTok => 5,
            Platform::Reels => 8,
            Platform::Shorts => 3,
            Platform::YouTube => 5,
        }
    }
}

/// Cuts to at most `max` characters, at a word when it can.
fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let head: String = text.chars().take(max.saturating_sub(1)).collect();
    let at = head.rfind(char::is_whitespace).filter(|i| *i > max / 2).unwrap_or(head.len());
    format!("{}…", head[..at].trim_end())
}

/// The caption for one platform, from the kit. `chapters` are the
/// "0:00 Title" lines (only YouTube shows them).
pub fn caption(kit: &PostKit, platform: Platform) -> String {
    let tags: Vec<String> = kit.hashtags.iter().take(platform.hashtags()).map(|h| format!("#{}", h.trim_start_matches('#'))).collect();
    let title = kit.title.trim();
    let description = kit.description.trim();
    let mut parts: Vec<String> = Vec::new();
    match platform {
        Platform::TikTok => {
            // Short: the hook line, then a few tags.
            parts.push(if title.is_empty() { cut(description, 150) } else { title.to_owned() });
        }
        Platform::Reels => {
            if !title.is_empty() && !description.starts_with(title) {
                parts.push(title.to_owned());
            }
            if !description.is_empty() {
                parts.push(description.to_owned());
            }
        }
        Platform::Shorts => {
            if !description.is_empty() {
                parts.push(description.to_owned());
            }
        }
        Platform::YouTube => {
            if !description.is_empty() {
                parts.push(description.to_owned());
            }
            if !kit.chapters.is_empty() {
                parts.push(kit.chapter_lines());
            }
        }
    }
    let mut tag_line = tags.join(" ");
    if platform == Platform::Shorts {
        tag_line = if tag_line.is_empty() { "#Shorts".into() } else { format!("#Shorts {tag_line}") };
    }
    let body = parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n");
    let room = platform.limit().saturating_sub(tag_line.chars().count() + 2);
    let body = cut(&body, room);
    [body, tag_line].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// A title for YouTube: at most 100 characters.
pub fn youtube_title(kit: &PostKit) -> String {
    cut(kit.title.trim(), 100)
}

/// When to post and how early to remind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub title: String,
    pub description: String,
    /// When to post, in seconds since 1970 (UTC).
    pub at: i64,
    /// Remind this many minutes before (0: at the time).
    pub minutes_before: u32,
    /// The person's time zone, such as "Asia/Riyadh", and its offset from
    /// UTC at that moment in minutes. Without it, times are written in UTC.
    #[serde(default)]
    pub zone: Option<Zone>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Zone {
    pub tzid: String,
    pub offset_minutes: i32,
}

/// How long the calendar entry lasts.
const EVENT_MINUTES: i64 = 15;

/// Year, month, day, hour, minute, second of seconds since 1970 (UTC).
pub fn civil(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, (rest / 3600) as u32, (rest / 60 % 60) as u32, (rest % 60) as u32)
}

/// "20261206T150000", in local time (no zone mark).
fn stamp(secs: i64) -> String {
    let (y, m, d, hh, mm, ss) = civil(secs);
    format!("{y:04}{m:02}{d:02}T{hh:02}{mm:02}{ss:02}")
}

/// "20261206T150000Z".
pub fn utc_stamp(secs: i64) -> String {
    format!("{}Z", stamp(secs))
}

/// Text as an iCalendar TEXT value: backslash, semicolon, comma and line
/// breaks escaped.
pub fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c if c.is_control() && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// Folds a content line: at most 75 octets a line, continued on the next
/// after a CRLF and a space, never inside a character.
pub fn fold(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + line.len() / 70 * 3);
    let mut used = 0;
    for c in line.chars() {
        let n = c.len_utf8();
        if used + n > 75 {
            out.push_str("\r\n ");
            used = 1;
        }
        out.push(c);
        used += n;
    }
    out
}

/// A zone name safe as a TZID value without quotes, or None.
fn clean_tzid(tzid: &str) -> Option<&str> {
    let ok = !tzid.is_empty() && tzid.len() <= 64 && tzid.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '+' | '-'));
    ok.then_some(tzid)
}

/// "+0300", "-0430".
fn offset_text(minutes: i32) -> String {
    let sign = if minutes < 0 { '-' } else { '+' };
    let m = minutes.unsigned_abs();
    format!("{sign}{:02}{:02}", m / 60, m % 60)
}

/// The calendar file: one event at the posting time with an alarm before
/// it. `uid` must be unique (an address-like "…@qassa"); `now` is when the
/// file is made (seconds since 1970), for DTSTAMP.
pub fn ics(r: &Reminder, uid: &str, now: i64) -> String {
    let end = r.at + EVENT_MINUTES * 60;
    let zone = r.zone.as_ref().filter(|z| clean_tzid(&z.tzid).is_some() && z.offset_minutes.abs() <= 18 * 60);
    let mut lines: Vec<String> =
        vec!["BEGIN:VCALENDAR".into(), "VERSION:2.0".into(), "PRODID:-//Qassa//Post reminder//EN".into(), "CALSCALE:GREGORIAN".into(), "METHOD:PUBLISH".into()];
    let (start_line, end_line) = match zone {
        Some(z) => {
            let off = i64::from(z.offset_minutes) * 60;
            lines.extend([
                "BEGIN:VTIMEZONE".into(),
                format!("TZID:{}", z.tzid),
                "BEGIN:STANDARD".into(),
                "DTSTART:19700101T000000".into(),
                format!("TZOFFSETFROM:{}", offset_text(z.offset_minutes)),
                format!("TZOFFSETTO:{}", offset_text(z.offset_minutes)),
                "END:STANDARD".into(),
                "END:VTIMEZONE".into(),
            ]);
            (format!("DTSTART;TZID={}:{}", z.tzid, stamp(r.at + off)), format!("DTEND;TZID={}:{}", z.tzid, stamp(end + off)))
        }
        None => (format!("DTSTART:{}", utc_stamp(r.at)), format!("DTEND:{}", utc_stamp(end))),
    };
    let summary = escape_text(r.title.trim());
    let trigger = if r.minutes_before == 0 { "PT0S".to_owned() } else { format!("-PT{}M", r.minutes_before.min(7 * 24 * 60)) };
    lines.extend([
        "BEGIN:VEVENT".into(),
        format!("UID:{}", escape_text(uid)),
        format!("DTSTAMP:{}", utc_stamp(now)),
        start_line,
        end_line,
        format!("SUMMARY:{summary}"),
    ]);
    if !r.description.trim().is_empty() {
        lines.push(format!("DESCRIPTION:{}", escape_text(r.description.trim())));
    }
    lines.extend([
        "BEGIN:VALARM".into(),
        "ACTION:DISPLAY".into(),
        format!("DESCRIPTION:{summary}"),
        format!("TRIGGER:{trigger}"),
        "END:VALARM".into(),
        "END:VEVENT".into(),
        "END:VCALENDAR".into(),
    ]);
    let mut out = String::new();
    for l in lines {
        out.push_str(&fold(&l));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::postkit::Chapter;
    use qassa_timeline::Time;

    fn kit() -> PostKit {
        PostKit {
            title: "Three filming tips".into(),
            description: "Light from a window, phone upright, and say the hook first.".into(),
            chapters: vec![
                Chapter { at: Time::ZERO, title: "Light".into() },
                Chapter { at: Time::from_seconds(20.0), title: "Phone".into() },
                Chapter { at: Time::from_seconds(40.0), title: "Hook".into() },
            ],
            hashtags: vec!["Filming".into(), "#PhoneVideo".into(), "تصوير".into(), "Tips".into(), "Creator".into(), "Extra".into()],
            by: "rules".into(),
        }
    }

    #[test]
    fn each_platform_gets_its_own_caption() {
        let k = kit();
        let tiktok = caption(&k, Platform::TikTok);
        assert_eq!(tiktok, "Three filming tips\n\n#Filming #PhoneVideo #تصوير #Tips #Creator");
        let reels = caption(&k, Platform::Reels);
        assert!(reels.starts_with("Three filming tips\n\nLight from a window"));
        assert!(reels.ends_with("#Extra"));
        let shorts = caption(&k, Platform::Shorts);
        assert!(shorts.ends_with("#Shorts #Filming #PhoneVideo #تصوير"), "{shorts}");
        let youtube = caption(&k, Platform::YouTube);
        assert!(youtube.contains("0:00 Light\n0:20 Phone\n0:40 Hook"), "{youtube}");
        assert!(!tiktok.contains("0:00"));
        assert_eq!(youtube_title(&k), "Three filming tips");
    }

    #[test]
    fn captions_keep_to_the_platforms_length() {
        let mut k = kit();
        k.title = String::new();
        k.description = "word ".repeat(1000);
        let c = caption(&k, Platform::Reels);
        assert!(c.chars().count() <= Platform::Reels.limit(), "{}", c.chars().count());
        assert!(c.contains("…\n\n#Filming"));
        assert!(caption(&k, Platform::TikTok).starts_with("word word"));
    }

    #[test]
    fn dates_are_counted_from_1970() {
        assert_eq!(civil(0), (1970, 1, 1, 0, 0, 0));
        // 2026-12-06 15:00:00 UTC.
        assert_eq!(civil(1_796_569_200), (2026, 12, 6, 15, 0, 0));
        // A leap day.
        assert_eq!(civil(951_782_400), (2000, 2, 29, 0, 0, 0));
        assert_eq!(utc_stamp(1_796_569_200), "20261206T150000Z");
    }

    #[test]
    fn text_values_are_escaped() {
        assert_eq!(escape_text("a, b; c\\d\r\nnext"), "a\\, b\\; c\\\\d\\nnext");
    }

    #[test]
    fn long_lines_fold_at_75_octets_without_breaking_a_letter() {
        let line = format!("DESCRIPTION:{}", "ع".repeat(100));
        let folded = fold(&line);
        for (i, part) in folded.split("\r\n").enumerate() {
            assert!(part.len() <= 75, "line {i} is {} octets", part.len());
            if i > 0 {
                assert!(part.starts_with(' '));
            }
        }
        // Unfolding gives the line back.
        assert_eq!(folded.replace("\r\n ", ""), line);
        assert_eq!(fold("SHORT:yes"), "SHORT:yes");
    }

    #[test]
    fn the_reminder_is_a_valid_calendar_in_utc() {
        let r = Reminder {
            title: "Post: Three tips, today".into(),
            description: "Caption is in the folder.\nGood luck!".into(),
            at: 1_796_569_200,
            minutes_before: 15,
            zone: None,
        };
        let text = ics(&r, "post-1@qassa", 1_796_500_000);
        assert!(text.ends_with("END:VCALENDAR\r\n"));
        assert!(!text.replace("\r\n", "").contains('\n'), "bare line feeds");
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines[0], "BEGIN:VCALENDAR");
        for want in [
            "VERSION:2.0",
            "UID:post-1@qassa",
            "DTSTAMP:20261205T194640Z",
            "DTSTART:20261206T150000Z",
            "DTEND:20261206T151500Z",
            "SUMMARY:Post: Three tips\\, today",
            "DESCRIPTION:Caption is in the folder.\\nGood luck!",
            "TRIGGER:-PT15M",
            "ACTION:DISPLAY",
        ] {
            assert!(lines.contains(&want), "missing {want} in\n{text}");
        }
        assert!(!text.contains("VTIMEZONE"));
        let begins = lines.iter().filter(|l| l.starts_with("BEGIN:")).count();
        let ends = lines.iter().filter(|l| l.starts_with("END:")).count();
        assert_eq!(begins, ends);
    }

    #[test]
    fn with_a_time_zone_the_times_are_local_and_the_zone_is_described() {
        let zone = Zone { tzid: "Asia/Riyadh".into(), offset_minutes: 180 };
        let r = Reminder { title: "انشر الفيديو".into(), description: String::new(), at: 1_796_569_200, minutes_before: 0, zone: Some(zone) };
        let text = ics(&r, "post-2@qassa", 1_796_500_000);
        for want in [
            "TZID:Asia/Riyadh",
            "TZOFFSETTO:+0300",
            "DTSTART;TZID=Asia/Riyadh:20261206T180000",
            "DTEND;TZID=Asia/Riyadh:20261206T181500",
            "TRIGGER:PT0S",
            "SUMMARY:انشر الفيديو",
        ] {
            assert!(text.contains(want), "missing {want} in\n{text}");
        }
        assert!(!text.contains("DESCRIPTION:\r\n"));
        // A zone name that could break the file is left out for UTC.
        let odd = Reminder { zone: Some(Zone { tzid: "Bad;Zone".into(), offset_minutes: 60 }), ..r.clone() };
        assert!(ics(&odd, "x@qassa", 0).contains("DTSTART:20261206T150000Z"));
        let west = Reminder { zone: Some(Zone { tzid: "America/St_Johns".into(), offset_minutes: -210 }), ..r };
        assert!(ics(&west, "x@qassa", 0).contains("TZOFFSETFROM:-0330"));
    }
}
