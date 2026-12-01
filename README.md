# Manatee File Manager

[![CI](https://github.com/StarSparkleNova/manatee-file-manager/actions/workflows/ci.yml/badge.svg)](https://github.com/StarSparkleNova/manatee-file-manager/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-stable-orange.svg?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/platform-Linux-blue.svg?logo=linux&logoColor=white)](https://www.kernel.org/)
[![Last commit](https://img.shields.io/github/last-commit/StarSparkleNova/manatee-file-manager.svg)](https://github.com/StarSparkleNova/manatee-file-manager/commits/master)
[![Issues](https://img.shields.io/github/issues/StarSparkleNova/manatee-file-manager.svg)](https://github.com/StarSparkleNova/manatee-file-manager/issues)
[![Stars](https://img.shields.io/github/stars/StarSparkleNova/manatee-file-manager.svg?style=flat&label=Stars)](https://github.com/StarSparkleNova/manatee-file-manager/stargazers)
[![Repo size](https://img.shields.io/github/repo-size/StarSparkleNova/manatee-file-manager.svg)](https://github.com/StarSparkleNova/manatee-file-manager)
[![Latest release](https://img.shields.io/github/v/release/StarSparkleNova/manatee-file-manager.svg)](https://github.com/StarSparkleNova/manatee-file-manager/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/StarSparkleNova/manatee-file-manager/total.svg)](https://github.com/StarSparkleNova/manatee-file-manager/releases)

A fast, native-feeling file manager for the Linux desktop, written in Rust with
[egui/eframe](https://github.com/emilk/egui). Every line of code in this project
was written from scratch.

![Manatee icon](assets/icons/manatee-256.png)

## Features

### Navigation
- **Tabs** — open as many folders as you need in one window.
- **Split view** — show two folders side by side (F3) with a draggable divider,
  so copying and moving between them is a single drag.
- **Reopen closed tab** — Ctrl+Y restores the most recently closed tab.
- **Back / forward / up** history per pane, plus editable breadcrumb location
  bar (Ctrl+L).
- **Recent folders** — the sidebar keeps a list of recently visited directories;
  entries can be removed individually and the list can be turned off in Settings.
- **Places sidebar** — Home, Desktop, Documents, Downloads, Music, Pictures,
  Videos, Trash, bookmarks, recent folders and mounted devices. Drop files onto
  any place to move or copy them there; drop onto Trash to delete.

### Views
- **Icon view** — zoomable grid (Ctrl+`+`/`-`/`0`) with two-line elided labels.
- **Details view** — sortable columns for name, size, type and modification
  date; click a header to sort, click again to reverse.
- **Hidden files** toggle (Ctrl+H) and a per-pane quick filter.
- **Recursive search** (Ctrl+F) with glob support (`*.rs`, `photo?.png`),
  progress indicator and result list.

### File operations
- Copy, move, rename, batch rename, delete, restore.
- **Background jobs** with a floating progress panel, per-job cancel and live
  speed/size readouts.
- **Conflict resolution** — keep both, replace or skip when targets exist.
- **Undo** (Ctrl+Z) for rename, batch rename, move, copy, create and trash.
- **Trash** implemented to the XDG specification, with restore and permanent
  delete.
- **Archives** — create `.tar.gz`, `.tar.xz` and `.zip`. *Extract Here* unpacks
  into a new folder named after the archive; *Extract to…* lets you pick the
  destination.
- **Paste into folder** from the context menu, and **Open in New Window**.

### Information
- **Information panel** (F11) with a large thumbnail or icon preview, metadata,
  permissions, folder size calculation and SHA-256/MD5 checksums.
- **Properties dialog** showing location, type, timestamps, owner/group, link
  targets, contents count and editable permission bits.
- **Status bar** with selection summary and free space.

### Integration
- **System SVG icon theme** with asynchronous image and PDF thumbnails.
- **Default applications** via `.desktop` entries, plus an **Open With…** picker.
- **Open Terminal Here** using your configured terminal.
- **Remote locations** through GVfs (`sftp://`, `smb://`, `ftp://`, `dav://`).
- **Mount management** — removable devices appear in the sidebar and can be
  ejected from their context menu.
- **Drag & drop everywhere** — move or copy between panes, tabs, breadcrumbs,
  places, bookmarks, devices and recent folders. Hover over a tab or folder
  while dragging to spring-load it open.
- **Ergonomic layout** — resizable sidebar, information and split panes that
  remember their widths, a tab strip that scrolls instead of overflowing, and an
  information panel that steps aside on narrow windows.
- **Distinct identity** — an ocean-teal accent, pill-shaped tabs, a capsule
  toolbar and a card-style sidebar give Manatee its own look, while the window
  and icon theme still follow the desktop colour scheme. Dark and light themes
  and a full keyboard shortcut set (F1).

## Downloads

Prebuilt Linux binaries (x86_64 and aarch64) and a source archive are
attached to every [release](https://github.com/StarSparkleNova/manatee-file-manager/releases).

**One-line install** (no Rust toolchain required):

```sh
curl -fsSL https://raw.githubusercontent.com/StarSparkleNova/manatee-file-manager/master/install-online.sh | sh
```

This downloads the right build for your architecture and installs it,
its icons and its desktop entry into `~/.local`. Use `PREFIX=/usr/local`
to install system-wide.

Prefer to do it by hand? Download the archive for your architecture from
the [releases page](https://github.com/StarSparkleNova/manatee-file-manager/releases),
unpack it and run `./manatee`, or copy the bundled icons and
`manatee.desktop` into `~/.local/share` as described in `install.sh`.

## Packages

Packaging recipes for the AUR, Flatpak/Flathub, Snap and AppStream live in
[`packaging/`](packaging/README.md).

## Documentation

User and developer docs live in [`wiki/`](wiki/Home.md): installation, usage,
shortcuts, drag & drop, search, archives, Trash, configuration, troubleshooting
and a development/architecture guide.

## Building

Requirements: a recent stable Rust toolchain and the usual Linux desktop
libraries (Wayland or X11, OpenGL). On Fedora:

```sh
sudo dnf install rust cargo gcc pkg-config \
    libxkbcommon-devel wayland-devel mesa-libGL-devel
```

Then:

```sh
cargo build --release
```

Run the tests with:

```sh
cargo test
```

## Installing

The included script installs the binary, icons and desktop entry for the
current user:

```sh
./install.sh            # builds and installs into ~/.local
./install.sh --system   # installs into /usr/local (uses sudo)
```

After installation Manatee appears in the application menu as **Manatee** and
can open folders passed on the command line:

```sh
manatee ~/Downloads
```

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| Ctrl+T / Ctrl+W | New tab / close tab |
| Ctrl+Y | Reopen last closed tab |
| Ctrl+Tab | Next / previous tab |
| Ctrl+, | Settings |
| Ctrl+N | New window |
| Ctrl+Shift+N, F10 | New folder |
| F2 | Rename |
| F3 | Toggle split view |
| F4 | Open terminal here |
| F5, Ctrl+R | Reload |
| F9 | Toggle sidebar |
| F11 | Toggle information panel |
| Ctrl+L | Edit location |
| Ctrl+F | Search this folder |
| Ctrl+H | Show hidden files |
| Ctrl+C / X / V | Copy / cut / paste |
| Ctrl+Z | Undo |
| Ctrl+1 / Ctrl+2 | Focus left / right pane |
| Ctrl+A | Select all |
| Delete | Move to Trash |
| Shift+Delete | Delete permanently |
| Alt+← / → | Back / forward |
| Alt+↑, Backspace | Go up |
| Enter | Open selection |
| Space | Toggle selection |
| Ctrl++ / - / 0 | Zoom icons |

## Configuration

Settings are stored as JSON under `$XDG_CONFIG_HOME/manatee/config.json`
(usually `~/.config/manatee/config.json`). The `MANATEE_CONFIG_DIR` environment
variable overrides the location, which is handy for testing.

## Architecture

| Module | Responsibility |
| --- | --- |
| `app.rs` | Application state, panes, tabs, actions and shortcuts |
| `chrome.rs` | Tab strip, toolbar, sidebar, information panel, status bar |
| `view.rs` | Icon and details views, selection, drag and drop |
| `dialogs.rs` | Modal dialogs (rename, properties, settings, …) |
| `overlays.rs` | Toasts, operation progress, drop hints, drag ghost |
| `fs.rs` | Directory reading, sorting, formatting and file helpers |
| `ops.rs` | Background file-operation jobs |
| `trash.rs` | XDG Trash implementation |
| `search.rs` | Recursive search and glob matching |
| `desktop.rs` | `.desktop` entries and default applications |
| `icons.rs` | System SVG icon index and thumbnails |
| `mounts.rs` | Mount discovery and ejection |
| `theme.rs` / `widgets.rs` | Palette, fonts and custom widgets |
| `config.rs` / `undo.rs` | Persistence and undo history |

## License

MIT. The application icon is derived from the image supplied with the project.