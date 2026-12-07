//! What is kept with everything the pack makes, like a stock credit: the
//! AI mark (so the ready-to-post check asks for the AI label, and the
//! project knows it holds AI-made things) and the model's name, maker and
//! licence.

use crate::catalog::pack;
use crate::Kind;
use qassa_timeline::{AiKind, AiMade, Credit, Id, Op, Timeline};
use std::path::Path;

/// Where the credits say it came from.
pub const MADE_HERE: &str = "Made with AI on this computer";

/// The AI mark for what `kind` made.
pub fn mark(kind: Kind) -> AiMade {
    let kind = match kind {
        Kind::Picture => AiKind::MadePicture,
        Kind::Clip => AiKind::MadeClip,
        Kind::Depth => AiKind::DepthMotion,
        Kind::Music => AiKind::MadeMusic,
    };
    // No person's voice or face is in it.
    AiMade { kind, voice: String::new() }
}

/// The credit for what `kind` made: the model, its makers and licence.
pub fn credit(kind: Kind) -> Credit {
    // e.g. "Z-Image-Turbo with Qwen3-4B-Instruct-2507 text encoder (Apache-2.0),
    // FLUX.1 schnell VAE (Apache-2.0) · stable-diffusion.cpp (MIT)".
    let p = pack(kind);
    Credit {
        source_url: p.page.into(),
        author: p.maker.into(),
        licence: p.licence.into(),
        site: MADE_HERE.into(),
        title: if p.with.is_empty() { format!("{} · {}", p.model, p.runtime_name) } else { format!("{} with {} · {}", p.model, p.with, p.runtime_name) },
        licence_url: licence_url(p.licence).into(),
    }
}

fn licence_url(licence: &str) -> &'static str {
    match licence {
        "Apache-2.0" => "https://www.apache.org/licenses/LICENSE-2.0",
        "MIT" => "https://opensource.org/license/mit",
        _ => "",
    }
}

/// What made a file in the pack's own folder (`made`), from its name:
/// the files it writes are "made-picture-…", "made-clip-…", "made-depth-…"
/// and "qassa-music-words-…". None for anything else.
pub fn made_kind(path: &Path, made: &Path) -> Option<Kind> {
    if !path.starts_with(made) {
        return None;
    }
    let name = path.file_name()?.to_string_lossy();
    [("made-picture-", Kind::Picture), ("made-clip-", Kind::Clip), ("made-depth-", Kind::Depth), ("qassa-music-words-", Kind::Music)]
        .into_iter()
        .find_map(|(p, k)| name.starts_with(p).then_some(k))
}

/// The marks and credits a project is missing for files the pack made,
/// however they got in (a scene, an import, the library): as ops, for an
/// import's own undo step.
pub fn missing_marks(tl: &Timeline, made: &Path) -> Vec<Op> {
    let mut ops = Vec::new();
    for (id, a) in &tl.assets {
        if tl.ai_made.contains_key(id) {
            continue;
        }
        if let Some(kind) = made_kind(Path::new(&a.path), made) {
            ops.push(Op::SetAiMade { asset: id.clone(), mark: Some(mark(kind)) });
            if !tl.credits.contains_key(id) {
                ops.push(Op::SetCredit { asset: id.clone(), credit: Some(credit(kind)) });
            }
        }
    }
    ops
}

/// The project as the ready-to-post check and the export note should see
/// it: with the marks of files the pack made, even if it lost them.
pub fn with_marks(tl: &Timeline, made: &Path) -> Timeline {
    let mut out = tl.clone();
    let missing: Vec<(Id, Kind)> = tl
        .assets
        .iter()
        .filter(|(id, _)| !tl.ai_made.contains_key(*id))
        .filter_map(|(id, a)| Some((id.clone(), made_kind(Path::new(&a.path), made)?)))
        .collect();
    for (id, kind) in missing {
        out.ai_made.insert(id.clone(), mark(kind));
        out.credits.entry(id).or_insert_with(|| credit(kind));
    }
    out
}

/// A plain note listing what in a video was made with AI, written next to
/// an exported file (`<video>.ai.txt`): Qassa does not write C2PA content
/// credentials into the file (that needs a signing certificate and the
/// heavy `c2pa` library), so this note and the platform's own AI label are
/// how it is said.
pub fn note(items: &[(String, AiMade, Option<Credit>)]) -> Option<String> {
    let made: Vec<_> = items.iter().filter(|(_, m, _)| m.kind.is_made()).collect();
    if made.is_empty() {
        return None;
    }
    let mut out = String::from("Made with AI (on this computer, with Qassa):\n");
    for (file, m, c) in made {
        let what = match m.kind {
            AiKind::MadePicture => "picture made from words",
            AiKind::MadeClip => "video made from words",
            AiKind::MadeMusic => "music made from words",
            AiKind::DepthMotion => "real photo moved in depth by AI",
            _ => "made with AI",
        };
        match c {
            Some(c) => out.push_str(&format!("- {file}: {what} — {} ({}, {})\n", c.title, c.author, c.licence)),
            None => out.push_str(&format!("- {file}: {what}\n")),
        }
    }
    out.push_str("\nTurn on the platform's \"AI-generated\" label when you post.\n");
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_the_pack_made_keep_their_mark_however_they_got_in() {
        let made = Path::new("/data/make/made");
        assert_eq!(made_kind(&made.join("made-picture-1.png"), made), Some(Kind::Picture));
        assert_eq!(made_kind(&made.join("made-depth-2.mp4"), made), Some(Kind::Depth));
        assert_eq!(made_kind(&made.join("qassa-music-words-3.wav"), made), Some(Kind::Music));
        assert_eq!(made_kind(Path::new("/home/me/made-picture-1.png"), made), None, "only in the pack's folder");
        assert_eq!(made_kind(&made.join("holiday.jpg"), made), None);
        let mut tl = Timeline::default();
        for (id, path) in [("a", made.join("made-clip-9.mp4")), ("b", "/home/me/beach.jpg".into())] {
            let asset = qassa_timeline::Asset {
                id: Id::new(id),
                kind: qassa_timeline::AssetKind::Video,
                path: path.display().to_string(),
                duration: qassa_timeline::Time::from_seconds(2.0),
                width: 64,
                height: 64,
                has_audio: false,
                audio: Default::default(),
            };
            tl.assets.insert(Id::new(id), asset);
        }
        let ops = missing_marks(&tl, made);
        assert_eq!(ops.len(), 2, "a mark and a credit for the made clip only: {ops:?}");
        let seen = with_marks(&tl, made);
        assert_eq!(seen.ai_made.get(&Id::new("a")).map(|m| m.kind), Some(AiKind::MadeClip));
        assert!(seen.credits.get(&Id::new("a")).is_some_and(|c| c.title.contains("Wan")));
        assert!(!seen.ai_made.contains_key(&Id::new("b")));
        // Already marked: nothing more.
        let mut marked = tl.clone();
        marked.ai_made.insert(Id::new("a"), mark(Kind::Clip));
        assert!(missing_marks(&marked, made).is_empty());
    }

    #[test]
    fn every_made_thing_carries_its_model_and_licence() {
        for k in Kind::ALL {
            let c = credit(k);
            assert!(!c.licence.is_empty() && !c.licence_url.is_empty() && !c.author.is_empty(), "{k:?}");
            assert!(c.title.contains(pack(k).model) && c.source_url.starts_with("https://"));
            assert!(c.title.contains(pack(k).with));
            assert!(!c.needs_credit() && !c.share_alike(), "open licences ask nothing of the video");
            assert_eq!(c.site, MADE_HERE);
            let m = mark(k);
            assert!(m.kind.is_made() && !m.kind.is_picture(), "{k:?}: made, no face changed");
            assert!(m.voice.is_empty());
        }
        assert_eq!(mark(Kind::Depth).kind, AiKind::DepthMotion);
    }

    #[test]
    fn the_export_note_lists_only_made_things() {
        let cloned = AiMade { kind: AiKind::ClonedVoice, voice: "Sara".into() };
        assert_eq!(note(&[("vo.wav".into(), cloned.clone(), None)]), None);
        let n = note(&[("bg.png".into(), mark(Kind::Picture), Some(credit(Kind::Picture))), ("vo.wav".into(), cloned, None)]).unwrap();
        assert!(n.contains("bg.png: picture made from words — Z-Image-Turbo") && n.contains("Apache-2.0"), "{n}");
        assert!(!n.contains("vo.wav"));
    }
}
