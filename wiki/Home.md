# Manatee File Manager

A fast, lightweight file manager for the Linux desktop, written in Rust with [egui](https://github.com/emilk/egui). One self-contained binary, no desktop-environment dependencies.

## Why Manatee?

- **One binary** — no Qt/KDE libs, no plugins to install.
- **Fast and small** — quick startup, low memory, no background indexer.
- **Same everywhere** — runs on Plasma, GNOME, XFCE, bare Wayland or X11.
- **Everything built in** — tabs, split view, search, previews, archives, Trash, remote mounts.

## Where to go next

- [[Installation]] — one-line install, packages, building from source
- [[Usage]] — the main window, views, navigation
- [[Keyboard-Shortcuts]] — every shortcut
- [[Drag-and-Drop]] — moving/copying between panes, tabs and places
- [[Search]] — recursive search and filters
- [[Archives]] — create and extract
- [[Trash]] — restore and permanent delete
- [[Configuration]] — config file and settings
- [[Troubleshooting]] — common problems
- [[Development]] — architecture, build/test, contributing

## Quick start

```sh
curl -fsSL https://raw.githubusercontent.com/StarSparkleNova/manatee-file-manager/master/install-online.sh | sh
manatee ~/Downloads
```