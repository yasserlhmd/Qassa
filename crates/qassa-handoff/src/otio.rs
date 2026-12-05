//! OpenTimelineIO JSON (`.otio`): DaVinci Resolve, Premiere (through its
//! OTIO import), Avid and many pipeline tools read it.

use crate::common::{clip_name, file_url, num, place, Grid, Placed};
use qassa_timeline::{AssetKind, Timeline, Track, TrackKind};
use serde_json::{json, Value};

fn rt(frames: i64, grid: Grid) -> Value {
    json!({ "OTIO_SCHEMA": "RationalTime.1", "rate": grid.rate(), "value": frames as f64 })
}

fn range(start: i64, dur: i64, grid: Grid) -> Value {
    json!({ "OTIO_SCHEMA": "TimeRange.1", "duration": rt(dur, grid), "start_time": rt(start, grid) })
}

fn gap(dur: i64, grid: Grid) -> Value {
    json!({
        "OTIO_SCHEMA": "Gap.1",
        "metadata": {},
        "name": "",
        "source_range": range(0, dur, grid),
        "effects": [],
        "markers": [],
        "enabled": true,
    })
}

fn clip(p: &Placed, grid: Grid) -> Value {
    let a = p.asset;
    let available = if a.kind == AssetKind::Image { Value::Null } else { range(0, grid.frames(a.duration.0), grid) };
    let mut effects = Vec::new();
    if p.retimed() {
        effects.push(json!({
            "OTIO_SCHEMA": "LinearTimeWarp.1",
            "metadata": {},
            "name": "",
            "effect_name": "LinearTimeWarp",
            "time_scalar": p.clip.speed,
        }));
    }
    let mut qassa = json!({ "clip": p.clip.id.0 });
    if (p.clip.volume - 1.0).abs() > 1e-4 {
        qassa["volume"] = json!(num(p.clip.volume as f64).parse::<f64>().unwrap_or(1.0));
    }
    // OTIO ranges ignore time effects: the source range starts at the media
    // in point and lasts as long as the clip does on the timeline.
    json!({
        "OTIO_SCHEMA": "Clip.2",
        "metadata": { "qassa": qassa },
        "name": clip_name(&a.path),
        "source_range": range(p.src_in, p.dur, grid),
        "effects": effects,
        "markers": [],
        "enabled": true,
        "media_references": {
            "DEFAULT_MEDIA": {
                "OTIO_SCHEMA": "ExternalReference.1",
                "metadata": {},
                "name": clip_name(&a.path),
                "available_range": available,
                "available_image_bounds": null,
                "target_url": file_url(&a.path),
            }
        },
        "active_media_reference_key": "DEFAULT_MEDIA",
    })
}

fn track(tl: &Timeline, t: &Track, grid: Grid) -> Value {
    let mut children = Vec::new();
    let mut cursor = 0;
    for p in place(tl, t, grid) {
        if p.start > cursor {
            children.push(gap(p.start - cursor, grid));
        }
        children.push(clip(&p, grid));
        cursor = p.end();
    }
    let (kind, enabled) = match t.kind {
        TrackKind::Video => ("Video", !t.hidden),
        TrackKind::Audio => ("Audio", !t.muted),
    };
    json!({
        "OTIO_SCHEMA": "Track.1",
        "metadata": { "qassa": { "track": t.id.0, "muted": t.muted, "hidden": t.hidden } },
        "name": t.name,
        "source_range": null,
        "effects": [],
        "markers": [],
        "enabled": enabled,
        "children": children,
        "kind": kind,
    })
}

/// The timeline as OpenTimelineIO JSON. Video tracks come first, bottom
/// track first as OTIO stacks them; audio tracks follow.
pub fn to_otio(tl: &Timeline, name: &str) -> String {
    let grid = Grid::new(tl);
    let mut tracks: Vec<Value> = tl.tracks.iter().rev().filter(|t| t.kind == TrackKind::Video).map(|t| track(tl, t, grid)).collect();
    tracks.extend(tl.tracks.iter().filter(|t| t.kind == TrackKind::Audio).map(|t| track(tl, t, grid)));
    let s = &tl.settings;
    let doc = json!({
        "OTIO_SCHEMA": "Timeline.1",
        "metadata": { "qassa": { "width": s.width, "height": s.height, "sample_rate": s.sample_rate } },
        "name": name,
        "global_start_time": rt(0, grid),
        "tracks": {
            "OTIO_SCHEMA": "Stack.1",
            "metadata": {},
            "name": "tracks",
            "source_range": null,
            "effects": [],
            "markers": [],
            "enabled": true,
            "children": tracks,
        },
    });
    serde_json::to_string_pretty(&doc).expect("a JSON value always serializes")
}
