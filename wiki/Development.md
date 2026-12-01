# Development

A guide for contributors: how the code is organised, how a frame flows, and how to build, test and release.

## Architecture at a glance

Manatee is a single `eframe`/egui application. There is no separate UI toolkit, no plugin system and no background daemon — the process owns the window, the state and the worker threads.

```
main.rs            window creation, icon, starts the egui loop
  └─ app.rs        ManateeApp: state, panes/tabs, actions, shortcuts, undo
       ├─ chrome.rs    tab strip, toolbar, sidebar, info panel, status bar
       ├─ view.rs      icon/details views, selection, drag & drop
       ├─ dialogs.rs   modal dialogs (rename, properties, settings, …)
       ├─ overlays.rs  toasts, job progress, drop hints, drag ghost
       ├─ fs.rs        directory model, sorting, formatting, icons
       ├─ ops.rs       background file-operation jobs
       ├─ trash.rs     XDG Trash
       ├─ search.rs    recursive search worker
       ├─ desktop.rs   .desktop parsing and launching apps
       ├─ icons.rs     SVG icon cache + async thumbnails
       ├─ mounts.rs    /proc mounts and ejection
       ├─ theme.rs     palette, fonts, egui styling
       ├─ widgets.rs   custom-painted helpers
       ├─ config.rs    JSON persistence
       └─ undo.rs      bounded undo stack
```

### The frame loop

`ManateeApp::update` runs once per frame:

1. `begin_frame` — clear transient state, poll search/jobs, sync pane preferences.
2. `handle_shortcuts` — turn key events into `Action`s.
3. Render tab bar, toolbar, search row, sidebar, info, central view, status.
4. `apply_actions` — drain the action queue (runs again after the view).
5. Render dialogs and overlays.
6. `end_frame` — persist config/session, request repaints.

Rendering never mutates state directly: widgets push `Action`s, which are applied in step 4. This keeps the borrow checker happy and makes behaviour easy to follow.

### State model

- `ManateeApp` — everything: config, theme, icon cache, tabs, jobs, undo, clipboard, dialog.
- `Tab` — one or two `Pane`s plus the active index.
- `Pane` — location, history, entries, selection, view/sort, scroll state, cached visible indices.
- `UiState` — short-lived UI state (drag, rubber band, toasts, focus).
- `Config` — the persisted JSON document.

### Background jobs

`ops.rs` runs copy/move/delete/compress/extract on worker threads. Each job has an `Arc<Mutex<JobShared>>` with progress, cancellation and an optional `UndoEntry`. The UI polls finished jobs each frame, shows a progress panel, and refreshes views only when a job reports `mutates`.

### Drag & drop

`view.rs` registers `DropTarget`s (rect + path + kind + optional tab). `resolve_drag` runs each frame: it updates the hover timer for spring-loaded folders, and on release performs the copy/move (Ctrl = copy), with the same conflict handling as paste.

## Project layout

```
src/            Rust sources (see table above)
assets/icons/   generated app icons (16–512)
icon.jpg        original artwork
manatee.desktop desktop entry
install.sh      build-and-install locally
install-online.sh  download a release and install
.github/workflows/ CI and release pipelines
```

## Building and testing

```sh
cargo build            # debug
cargo build --release  # optimised
cargo test             # unit tests
cargo fmt --all        # format
cargo clippy --all-targets
```

The CI workflow runs fmt check, clippy, tests and a release build. The release workflow (on `v*` tags) builds x86_64 and aarch64 Linux binaries, packages them with icons/desktop entry, gates on a test job, and publishes a GitHub Release.

## Coding conventions

- `cargo fmt` is enforced; keep it clean.
- Prefer `Action`s over direct mutation from the UI.
- No `unwrap()` on user input or locks — recover from poisoning.
- Keep modules focused; UI rendering lives in `chrome.rs`/`view.rs`/`dialogs.rs`/`overlays.rs`, not `app.rs`.
- Document new public items with `///` and add inline notes for non-obvious logic.

## Adding a feature

1. Add an `Action` variant (if it is user-triggered).
2. Handle it in `apply_actions`.
3. Render any UI in the appropriate module.
4. Add a shortcut in `handle_shortcuts` and the shortcuts dialog.
5. Add/adjust tests, then run fmt, clippy and tests.

## Releasing

Bump `Cargo.toml`, commit, tag `vX.Y.Z` and push the tag. The release workflow builds and publishes the binaries and source archive automatically.