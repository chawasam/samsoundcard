// undo.rs — bounded snapshot stack of keymap clones.

use crate::model::Keymap;
use std::time::{Duration, Instant};

const CAP: usize = 200;

#[derive(Default)]
pub struct UndoStack {
    undo: Vec<Keymap>,
    redo: Vec<Keymap>,
    // When the last push came from push_coalesced: its time. Any other push clears it.
    burst: Option<Instant>,
}

impl UndoStack {
    pub fn new() -> Self {
        Self::default()
    }

    /// Like `push`, but edits arriving within 1.5 s of the previous coalesced edit share
    /// one undo step, so Ctrl+Z undoes a whole slider/trim drag instead of 50 ms of it.
    pub fn push_coalesced(&mut self, before: Keymap) {
        let now = Instant::now();
        let merge = self.burst.is_some_and(|t| now.duration_since(t) < Duration::from_millis(1500));
        if !merge {
            self.push(before);
        }
        self.burst = Some(now);
    }

    pub fn push(&mut self, before: Keymap) {
        self.burst = None;
        self.redo.clear();
        self.undo.push(before);
        if self.undo.len() > CAP {
            self.undo.remove(0);
        }
    }

    pub fn undo(&mut self, current: Keymap) -> Option<Keymap> {
        self.burst = None;
        let prev = self.undo.pop()?;
        self.redo.push(current);
        if self.redo.len() > CAP {
            self.redo.remove(0);
        }
        Some(prev)
    }

    pub fn redo(&mut self, current: Keymap) -> Option<Keymap> {
        self.burst = None;
        let next = self.redo.pop()?;
        self.undo.push(current);
        if self.undo.len() > CAP {
            self.undo.remove(0);
        }
        Some(next)
    }

    /// Forget all history. Used when another keymap replaces this one: undoing across files
    /// would restore keymap A while the path still points at file B.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.burst = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
