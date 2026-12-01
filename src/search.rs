//! Incremental, cancellable recursive search.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use walkdir::WalkDir;

use crate::fs::Entry;

pub enum SearchMsg {
    Results(Vec<Entry>),
    Done,
    #[allow(dead_code)]
    Error(String),
}

pub struct SearchHandle {
    pub rx: Receiver<SearchMsg>,
    #[allow(dead_code)]
    cancel: Arc<AtomicBool>,
    #[allow(dead_code)]
    pub query: String,
    #[allow(dead_code)]
    pub root: PathBuf,
}

impl SearchHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for SearchHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub fn start(root: PathBuf, query: String, show_hidden: bool) -> SearchHandle {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_thread = cancel.clone();
    let query_thread = query.clone();
    let root_thread = root.clone();

    thread::Builder::new()
        .name("manatee-search".into())
        .spawn(move || {
            run_search(root_thread, query_thread, show_hidden, tx, cancel_thread);
        })
        .ok();

    SearchHandle {
        rx,
        cancel,
        query,
        root,
    }
}

fn run_search(
    root: PathBuf,
    query: String,
    show_hidden: bool,
    tx: Sender<SearchMsg>,
    cancel: Arc<AtomicBool>,
) {
    let pattern: Vec<char> = query.to_lowercase().chars().collect();
    let glob = query.contains('*') || query.contains('?');
    let mut batch = Vec::with_capacity(64);
    let mut found = 0usize;
    let mut checked = 0usize;

    let walker = WalkDir::new(&root)
        .follow_links(false)
        .into_iter()
        .filter_entry(move |entry| {
            if entry.depth() == 0 {
                return true;
            }
            show_hidden || !is_hidden(entry.file_name())
        });

    for item in walker {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        checked += 1;
        if checked % 256 == 0 && tx.send(SearchMsg::Results(Vec::new())).is_err() {
            return;
        }
        let Ok(item) = item else { continue };
        if item.depth() == 0 {
            continue;
        }
        let name = item.file_name().to_string_lossy();
        let matched = if glob {
            glob_match(&pattern, &name.to_lowercase())
        } else {
            name.to_lowercase().contains(&query.to_lowercase())
        };
        if !matched {
            continue;
        }
        if let Some(entry) = Entry::from_path(item.path()) {
            batch.push(entry);
            found += 1;
        }
        if batch.len() >= 64 {
            if tx
                .send(SearchMsg::Results(std::mem::take(&mut batch)))
                .is_err()
            {
                return;
            }
        }
        if found >= 5000 {
            break;
        }
    }

    if !batch.is_empty() {
        let _ = tx.send(SearchMsg::Results(batch));
    }
    if !cancel.load(Ordering::Relaxed) {
        let _ = tx.send(SearchMsg::Done);
    }
}

fn is_hidden(name: &std::ffi::OsStr) -> bool {
    name.to_string_lossy().starts_with('.')
}

/// Case-insensitive wildcard matching (`*`, `?`) used by the quick filter.
pub fn glob_match(pattern: &[char], text: &str) -> bool {
    let text: Vec<char> = text.chars().flat_map(|c| c.to_lowercase()).collect();
    let (mut p, mut t) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;

    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            p += 1;
            mark = t;
        } else if let Some(star_pos) = star {
            p = star_pos + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

pub fn quick_filter_matches(name: &str, filter: &str) -> bool {
    let filter = filter.trim();
    if filter.is_empty() {
        return true;
    }
    if filter.contains('*') || filter.contains('?') {
        let pattern: Vec<char> = filter.to_lowercase().chars().collect();
        glob_match(&pattern, name)
    } else {
        name.to_lowercase().contains(&filter.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matching_supports_wildcards() {
        let pat = |s: &str| s.chars().collect::<Vec<_>>();
        assert!(glob_match(&pat("*.rs"), "main.rs"));
        assert!(glob_match(&pat("main.*"), "main.rs"));
        assert!(glob_match(&pat("m?in.rs"), "main.rs"));
        assert!(!glob_match(&pat("*.rs"), "main.py"));
        assert!(glob_match(&pat("*"), "anything"));
        assert!(glob_match(&pat("a*b*c"), "aXXbYYc"));
    }

    #[test]
    fn quick_filter_is_case_insensitive_substring() {
        assert!(quick_filter_matches("README.md", "readme"));
        assert!(quick_filter_matches("Photo.PNG", "photo"));
        assert!(!quick_filter_matches("notes.txt", "photo"));
        assert!(quick_filter_matches("main.rs", ""));
        assert!(quick_filter_matches("main.rs", "*.RS"));
    }
}
