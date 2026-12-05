//! Atomic, undoable application of edits.

use crate::command::Command;
use crate::model::Timeline;
use crate::ops::{EditResult, Op};
use serde::{Deserialize, Serialize};

/// One undoable step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub label: String,
    /// Ops as applied, in order.
    pub redo: Vec<Op>,
    /// Inverse ops, already in the order they must be applied to undo.
    pub undo: Vec<Op>,
}

/// Holds a timeline and its undo history.
///
/// Every change goes through [`Editor::execute`] or [`Editor::apply`]: the
/// ops are applied one by one, and if any fails, the ones already applied are
/// reversed, so the timeline is either fully changed or untouched.
#[derive(Clone, Debug, Default)]
pub struct Editor {
    timeline: Timeline,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    /// Increases on every change; lets the UI and the renderer cheaply know
    /// whether they are looking at the latest state.
    revision: u64,
}

impl Editor {
    pub fn new(timeline: Timeline) -> Editor {
        Editor { timeline, ..Editor::default() }
    }

    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// How many steps can be undone: lets a group of edits (a chat request)
    /// be undone back to exactly where it started.
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|t| t.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|t| t.label.as_str())
    }

    pub fn execute(&mut self, command: &Command) -> EditResult<()> {
        let ops = command_ops(&self.timeline, command)?;
        self.apply(command.label(), ops)
    }

    /// The ops that running `commands` one after another would apply, each
    /// seeing what the ones before it changed, and the timeline they leave.
    /// Nothing changes here: pass the ops to [`Editor::apply`] for one step.
    pub fn ops_for_all(&self, commands: &[Command]) -> EditResult<(Vec<Op>, Timeline)> {
        let mut scratch = self.timeline.clone();
        let mut all = Vec::new();
        for command in commands {
            let ops = command_ops(&scratch, command)?;
            let (applied, _) = apply_all(&mut scratch, ops)?;
            all.extend(applied);
        }
        Ok((all, scratch))
    }

    /// Runs several commands as one undoable step called `label`: all of
    /// them happen, or none (the first error is returned).
    pub fn execute_all(&mut self, label: &str, commands: &[Command]) -> EditResult<()> {
        let (ops, _) = self.ops_for_all(commands)?;
        self.apply(label, ops)
    }

    pub fn apply(&mut self, label: &str, ops: Vec<Op>) -> EditResult<()> {
        let (redo, undo) = apply_all(&mut self.timeline, ops)?;
        if redo.is_empty() {
            return Ok(());
        }
        self.undo.push(Transaction { label: label.to_owned(), redo, undo });
        self.redo.clear();
        self.revision += 1;
        Ok(())
    }

    /// Returns false when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some(tx) = self.undo.pop() else { return false };
        let (_, _) = apply_all(&mut self.timeline, tx.undo.clone()).expect("undo of a committed transaction cannot fail");
        self.redo.push(tx);
        self.revision += 1;
        true
    }

    /// Returns false when there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        let Some(tx) = self.redo.pop() else { return false };
        let (_, _) = apply_all(&mut self.timeline, tx.redo.clone()).expect("redo of an undone transaction cannot fail");
        self.undo.push(tx);
        self.revision += 1;
        true
    }
}

/// The ops of `command` on `tl`, with titles, stickers and library items
/// following the picture they start on when the command moves picture.
fn command_ops(tl: &Timeline, command: &Command) -> EditResult<Vec<Op>> {
    let mut ops = command.to_ops(tl)?;
    let moves_picture = matches!(
        command,
        Command::CutSource { .. } | Command::Delete { ripple: true, .. } | Command::KeepRanges { .. } | Command::MoveSpan { .. } | Command::SetSpeed { .. }
    );
    if moves_picture && (!tl.titles.is_empty() || !tl.stickers.is_empty() || !tl.overlays.is_empty()) {
        // Titles and stickers follow the picture they start on.
        let mut after = tl.clone();
        apply_all(&mut after, ops.clone())?;
        let titles = crate::graphics::follow_titles(tl, &after);
        if titles != after.titles {
            ops.push(Op::SetTitles { titles });
        }
        let stickers = crate::graphics::follow_stickers(tl, &after);
        if stickers != after.stickers {
            ops.push(Op::SetStickers { stickers });
        }
        let overlays = crate::graphics::follow_overlays(tl, &after);
        if overlays != after.overlays {
            ops.push(Op::SetOverlays { overlays });
        }
    }
    Ok(ops)
}

/// Applies ops in order. Returns (applied ops, inverse ops in undo order).
/// On failure, rolls back and returns the first error.
fn apply_all(tl: &mut Timeline, ops: Vec<Op>) -> EditResult<(Vec<Op>, Vec<Op>)> {
    let mut applied = Vec::with_capacity(ops.len());
    let mut inverses = Vec::with_capacity(ops.len());
    for op in ops {
        match op.clone().apply(tl) {
            Ok(inverse) => {
                applied.push(op);
                inverses.push(inverse);
            }
            Err(e) => {
                for inverse in inverses.into_iter().rev() {
                    inverse.apply(tl).expect("rollback cannot fail");
                }
                return Err(e);
            }
        }
    }
    inverses.reverse();
    Ok((applied, inverses))
}
