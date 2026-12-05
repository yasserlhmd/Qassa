//! # qassa-ads
//!
//! The logic behind "Make an ad": honest UGC ads from a product page,
//! pasted page text, or what the user tells us.
//!
//! The steps, each a module:
//! - [`page`] reads a product page (HTML the app already fetched) or
//!   pasted page text into a [`ProductCard`], every fact marked with where
//!   it came from.
//! - [`brief`] holds the [`AdBrief`] and picks at most five questions, only
//!   for what is still missing.
//! - [`plan`] recommends three angles, each with a format, a 15 s and a
//!   30 s script, five hooks and a shot list, filled from the bundled hook
//!   library (`hooks/ar.json`, `hooks/en.json`). No language model needed.
//! - [`check`] is the Ad check: experience, claims, tags and platform rules.
//! - [`variants`] names the hooks × lengths × shapes files, writes a caption
//!   per platform and gives each platform's safe zone.
//!
//! Nothing here touches the network or the disk: the app fetches the page
//! and hands the HTML over.

pub mod brief;
pub mod card;
pub mod check;
// Make a video from an idea
pub mod idea;
pub mod page;
pub mod plan;
mod text;
pub mod variants;

use serde::{Deserialize, Serialize};

pub use brief::{answer, questions, AdBrief, Dialect, Owner, Placement, Question, Who};
pub use card::{Fact, Price, ProductCard, Rating, Source};
pub use check::{check, Bilingual, CheckContext, Issue};
pub use page::{read_page, read_text};
pub use plan::{more_hooks, plan, AdPlan, Angle, Beat, BeatKind, Format, Hook, HookFamily, Script, Shot};
pub use variants::{caption, grid, safe_zone, Rect, Shape, Variant};
// Make a video from an idea
pub use idea::{idea_answer, idea_check, idea_plan, idea_questions, IdeaAngle, IdeaBrief, IdeaFormat, IdeaGoal, IdeaPlan, IdeaVoice};

/// A language: the app's language for questions, names and tips, or the
/// language a page is written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Lang {
    #[default]
    Ar,
    En,
}

impl Lang {
    /// "ar" or "en".
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ar => "ar",
            Lang::En => "en",
        }
    }

    /// Picks the text for this language.
    pub(crate) fn pick<'a>(self, ar: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Ar => ar,
            Lang::En => en,
        }
    }
}
