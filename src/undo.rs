//! Undo history for reversible file operations.

use std::path::PathBuf;

use crate::trash::TrashItem;

#[derive(Clone, Debug)]
pub enum UndoEntry {
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
    BatchRename {
        pairs: Vec<(PathBuf, PathBuf)>,
    },
    Move {
        pairs: Vec<(PathBuf, PathBuf)>,
    },
    Copy {
        created: Vec<PathBuf>,
    },
    Trash {
        items: Vec<TrashItem>,
    },
    Create {
        paths: Vec<PathBuf>,
        what: &'static str,
    },
}

impl UndoEntry {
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

#[derive(Default)]
pub struct UndoStack {
    entries: Vec<UndoEntry>,
}

impl UndoStack {
    pub fn push(&mut self, entry: UndoEntry) {
        self.entries.push(entry);
        if self.entries.len() > 40 {
            self.entries.remove(0);
        }
    }

    pub fn pop(&mut self) -> Option<UndoEntry> {
        self.entries.pop()
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
