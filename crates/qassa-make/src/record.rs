//! What is kept with everything the pack makes, like a stock credit: the
//! AI mark (so the ready-to-post check asks for the AI label, and the
//! project knows it holds AI-made things) and the model's name, maker and
//! licence.

use crate::catalog::pack;
use crate::Kind;
use qassa_timeline::{AiKind, AiMade, Credit};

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
    let p = pack(kind);
    Credit {
        source_url: p.page.into(),
        author: p.maker.into(),
        licence: p.licence.into(),
        site: MADE_HERE.into(),
        title: format!("{} · {}", p.model, p.runtime_name),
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
    fn every_made_thing_carries_its_model_and_licence() {
        for k in Kind::ALL {
            let c = credit(k);
            assert!(!c.licence.is_empty() && !c.licence_url.is_empty() && !c.author.is_empty(), "{k:?}");
            assert!(c.title.contains(pack(k).model) && c.source_url.starts_with("https://"));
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
