# Troubleshooting

## Manatee doesn't appear in the application menu

The desktop entry or icons are missing. Reinstall, then refresh the caches:

```sh
update-desktop-database ~/.local/share/applications
gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor
```

## It isn't the default file manager

```sh
xdg-mime default manatee.desktop inode/directory
```

Or set it in your desktop's *Default Applications* settings.

## `manatee: command not found`

`~/.local/bin` is not on your `PATH`. Add:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

## No icons / wrong icons

Manatee loads the system Breeze/hicolor SVG themes. Install an icon theme (e.g. `breeze-icons`) and make sure `gtk-update-icon-cache` has run.

## No thumbnails

Thumbnails need the image to be a supported type and, for PDFs, `pdftoppm` (poppler-utils) installed. Large images are skipped for performance.

## Archives won't extract

Extraction uses external tools: `unzip` for ZIP, `tar` for tar variants, `7z` for 7z/RAR. Install the matching package.

## Remote locations fail

Remote mounts use `gio` (GVfs). Install `gvfs` and the relevant backend (`gvfs-sftp`, `gvfs-smb`, …).

## Terminal doesn't open

Set the correct command in Settings → Terminal, or install one of the common emulators (`konsole`, `gnome-terminal`, `xterm`).

## Reset all settings

Delete the config file:

```sh
rm ~/.config/manatee/config.json
```