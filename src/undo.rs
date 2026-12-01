//! Undo history for reversible file operations.
//!
//! Each entry records enough information to invert one operation (for example
//! the before/after paths of a rename). The stack is bounded so a long session
//! cannot grow it without limit.

use std::path::PathBuf;

use crate::trash::TrashItem;

/// A single reversible operation.
#[derive(Clone, Debug)]
pub enum UndoEntry {
    /// A single file or folder was renamed.
    Rename { from: PathBuf, to: PathBuf },
    /// Several items were renamed in one batch.
    BatchRename { pairs: Vec<(PathBuf, PathBuf)> },
    /// Items were moved; each pair is `(old, new)`.
    Move { pairs: Vec<(PathBuf, PathBuf)> },
    /// Items were copied; undo removes the created paths.
    Copy { created: Vec<PathBuf> },
    /// Items were moved to the Trash; undo restores them.
    Trash { items: Vec<TrashItem> },
    /// Files or folders were created; undo removes them.
    Create {
        paths: Vec<PathBuf>,
        what: &'static str,
    },
}

impl UndoEntry {
    /// Short description used in the status bar / toasts.
    pub fn label(&self) -> String {
        match self {
            Self::Rename { .. } => "Rename".to_string(),
            Self::BatchRename { pairs } => format!("Rename {} items", pairs.len()),
            Self::Move { pairs } => format!("Move {} items", pairs.len()),
            Self::Copy { created } => format!("Copy {} items", created.len()),
            Self::Trash { items } => format!("Move {} items to Trash", items.len()),
            Self::Create { what, .. } => format!("Create {what}"),
        }
    }
}

/// A bounded LIFO stack of undo entries.
#[derive(Default)]
pub struct UndoStack {
    entries: Vec<UndoEntry>,
}

impl UndoStack {
    /// Push an entry, dropping the oldest beyond the cap (40).
    pub fn push(&mut self, entry: UndoEntry) {
        self.entries.push(entry);
        if self.entries.len() > 40 {
            self.entries.remove(0);
        }
    }

    /// Pop the most recent entry.
    pub fn pop(&mut self) -> Option<UndoEntry> {
        self.entries.pop()
    }

    /// Discard all history.
    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Whether the stack is empty.
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
