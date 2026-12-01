# Configuration

## Settings dialog

Open **⚙ Settings** from the toolbar, the ☰ menu, or press `Ctrl+,`.

- **Appearance** — dark theme, thumbnails, folders before files.
- **Behaviour** — confirm before Trash, restore session, show hidden files, recent folders.
- **Terminal** — the command used by *Open Terminal Here* (default `konsole`).

## Config file

Settings are stored as JSON at:

```
$XDG_CONFIG_HOME/manatee/config.json
```

usually `~/.config/manatee/config.json`.

Set `MANATEE_CONFIG_DIR` to use a different directory (handy for testing):

```sh
MANATEE_CONFIG_DIR=/tmp/manatee-test manatee
```

The file is written atomically (temp file + rename) shortly after a change and on quit. Values are clamped on load, so a hand-edited file cannot break the layout.

### Key fields

| Field | Meaning |
| --- | --- |
| `dark` | Dark colour scheme |
| `view` | `icons` or `details` |
| `sort`, `ascending` | Default sort column and direction |
| `split`, `last_split_path` | Split view and its second folder |
| `show_sidebar`, `sidebar_width` | Sidebar visibility and width |
| `show_info`, `info_width` | Information panel visibility and width |
| `icon_size` | Icon size (24–128) |
| `bookmarks` | Sidebar bookmarks |
| `recent`, `recent_max` | Recently visited folders |
| `last_tabs` | Tabs restored on startup |
| `terminal` | Terminal command |

## Window size

The window geometry is saved automatically and restored on the next launch.