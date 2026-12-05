//! One synced thing (a file, a setting, a device) and the rule that decides
//! what to do when another device sends its version of it.

use crate::stamp::Stamp;
use serde::{Deserialize, Serialize};

/// A media file a project points at, found by its content so a copy on
/// another device can stand in for it whatever its path there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaRef {
    pub path: String,
    pub hash: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Value {
    /// A file, by the BLAKE3 hash of its bytes.
    File {
        hash: String,
        size: u64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        media: Vec<MediaRef>,
    },
    /// A small piece of data kept in the index itself (settings, devices).
    Data { value: serde_json::Value },
    /// Deleted.
    Gone,
}

impl Value {
    pub fn is_gone(&self) -> bool {
        matches!(self, Value::Gone)
    }

    /// The same content, whatever the stamps say.
    pub fn same_content(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::File { hash: a, .. }, Value::File { hash: b, .. }) => a == b,
            (a, b) => a == b,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub key: String,
    pub stamp: Stamp,
    /// The latest earlier version from each device that this one builds on
    /// (a version vector: one stamp per device, so it never needs trimming).
    #[serde(default)]
    pub history: Vec<Stamp>,
    /// The device id that made this version.
    pub by: String,
    pub value: Value,
}

/// Adds a stamp to a version vector, keeping only the newest per device.
fn note(v: &mut Vec<Stamp>, s: Stamp) {
    match v.iter_mut().find(|x| x.dev == s.dev) {
        Some(x) if s > *x => *x = s,
        Some(_) => {}
        None => v.push(s),
    }
}

impl Item {
    /// The next version of this item, made by `by` at `stamp`.
    pub fn next(&self, stamp: Stamp, by: &str, value: Value) -> Item {
        let mut history = self.history.clone();
        note(&mut history, self.stamp);
        history.sort_unstable_by(|a, b| b.cmp(a));
        Item { key: self.key.clone(), stamp, history, by: by.to_owned(), value }
    }

    /// Builds on `stamp`: it is this version, or a device's versions are
    /// made in order and this one has seen that device's version or a later one.
    pub fn knows(&self, stamp: Stamp) -> bool {
        std::iter::once(&self.stamp).chain(self.history.iter()).any(|h| h.dev == stamp.dev && *h >= stamp)
    }

    /// Remembers that the other version was seen (and set aside), so it is
    /// not news again; our own version stays as it is.
    pub fn learn(&mut self, other: &Item) {
        for s in other.history.iter().chain([&other.stamp]) {
            if !self.knows(*s) {
                note(&mut self.history, *s);
            }
        }
        self.history.sort_unstable_by(|a, b| b.cmp(a));
    }

    /// The other version's past folded into ours, for two versions that hold the same thing.
    pub fn absorb(&mut self, other: &Item) {
        let top = self.stamp.max(other.stamp);
        if other.stamp > self.stamp {
            self.by = other.by.clone();
        }
        let mut all = self.history.clone();
        for s in other.history.iter().chain([&self.stamp, &other.stamp]) {
            note(&mut all, *s);
        }
        all.retain(|s| *s != top);
        all.sort_unstable_by(|a, b| b.cmp(a));
        self.stamp = top;
        self.history = all;
    }
}

/// What to do with a version another device sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// We already have it or something newer that came from it.
    Ignore,
    /// Same content arrived along two paths: keep ours, learn its past.
    Absorb,
    /// It follows from ours (or we have nothing): take it.
    Take,
    /// Both devices changed it since they last agreed.
    Conflict { theirs_wins: bool },
}

pub fn decide(ours: Option<&Item>, theirs: &Item) -> Decision {
    let Some(ours) = ours else { return Decision::Take };
    if ours.knows(theirs.stamp) {
        return Decision::Ignore;
    }
    if ours.value.same_content(&theirs.value) {
        return Decision::Absorb;
    }
    if theirs.knows(ours.stamp) {
        return Decision::Take;
    }
    Decision::Conflict { theirs_wins: theirs.stamp > ours.stamp }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(ms: u64, dev: u64) -> Stamp {
        Stamp { ms, n: 0, dev }
    }
    fn file(h: &str) -> Value {
        Value::File { hash: h.into(), size: 1, media: vec![] }
    }
    fn first(ms: u64, h: &str) -> Item {
        Item { key: "projects/Trip.qassa".into(), stamp: st(ms, 1), history: vec![], by: "a".into(), value: file(h) }
    }

    #[test]
    fn a_newer_version_made_from_ours_is_taken() {
        let ours = first(10, "x");
        let theirs = ours.next(st(20, 2), "b", file("y"));
        assert_eq!(decide(Some(&ours), &theirs), Decision::Take);
        assert_eq!(decide(Some(&theirs), &ours), Decision::Ignore, "the old one is not news");
        assert_eq!(decide(None, &ours), Decision::Take);
    }

    #[test]
    fn two_edits_from_the_same_start_are_a_conflict_on_both_sides() {
        let base = first(10, "x");
        let a = base.next(st(20, 1), "a", file("a"));
        let b = base.next(st(30, 2), "b", file("b"));
        assert_eq!(decide(Some(&a), &b), Decision::Conflict { theirs_wins: true });
        assert_eq!(decide(Some(&b), &a), Decision::Conflict { theirs_wins: false }, "both devices pick the same winner");
    }

    #[test]
    fn the_same_change_reached_twice_is_merged_quietly() {
        let base = first(10, "x");
        let mut a = base.next(st(20, 1), "a", file("same"));
        let b = base.next(st(30, 2), "b", file("same"));
        assert_eq!(decide(Some(&a), &b), Decision::Absorb);
        a.absorb(&b);
        assert_eq!(a.stamp, st(30, 2));
        assert!(a.knows(st(20, 1)) && a.knows(st(10, 1)));
        assert_eq!(decide(Some(&a), &b), Decision::Ignore);
    }

    #[test]
    fn a_long_offline_editing_session_is_still_a_plain_update() {
        // Hours of autosaves on one device while the other is away.
        let base = first(1, "0");
        let mut it = base.next(st(2, 2), "b", file("b"));
        for i in 3..2000 {
            it = it.next(st(i, 1), "a", file(&i.to_string()));
        }
        assert!(it.history.len() <= 2, "one stamp per device: {:?}", it.history);
        assert_eq!(decide(Some(&base), &it), Decision::Take, "no false conflict copy");
        assert!(it.knows(st(2, 2)) && it.knows(st(1500, 1)) && !it.knows(st(5000, 1)));
    }

    #[test]
    fn the_winner_learns_the_loser_so_the_conflict_is_not_raised_again() {
        let base = first(10, "x");
        let mut a = base.next(st(20, 1), "a", file("a"));
        let b = base.next(st(30, 2), "b", file("b"));
        assert!(matches!(decide(Some(&b), &a), Decision::Conflict { .. }));
        let mut b2 = b.clone();
        b2.learn(&a);
        assert_eq!(b2.stamp, b.stamp);
        assert_eq!(decide(Some(&b2), &a), Decision::Ignore);
        assert_eq!(decide(Some(&a), &b2), Decision::Take, "the loser's device takes the winner quietly");
        a.learn(&b);
    }
}
