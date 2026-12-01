# Packaging

Files here let Manatee be distributed through the usual Linux channels. They
are kept in-tree so a release can be packaged without extra tooling.

## Contents

| File | Purpose |
| --- | --- |
| `PKGBUILD.bin` | Arch Linux **AUR** package using the prebuilt release binary (`manatee-bin`) |
| `PKGBUILD.git` | Arch Linux **AUR** package built from source (`manatee-git`) |
| `io.github.starsparklenova.manatee.json` | **Flatpak** manifest |
| `io.github.starsparklenova.manatee.metainfo.xml` | **AppStream** metadata (used by Flatpak, Snap and app stores) |
| `snapcraft.yaml` | **Snap** build recipe |

## AUR

Copy the appropriate file to a new AUR repo and push it:

```sh
git clone ssh://aur.archlinux.org/manatee-bin.git
cp packaging/PKGBUILD.bin manatee-bin/PKGBUILD
cd manatee-bin
makepkg --printsrcinfo > .SRCINFO
git add PKGBUILD .SRCINFO
git commit -m "manatee-bin 0.1.1"
git push
```

Repeat with `manatee-git` and `PKGBUILD.git` for the source build. Test locally
with `makepkg -si` before pushing.

## Flatpak / Flathub

1. Generate the cargo sources file (needs `flatpak-cargo-generator.py`):
   ```sh
   flatpak-cargo-generator.py Cargo.lock -o packaging/cargo-sources.json
   ```
2. Build locally to verify:
   ```sh
   flatpak-builder --user --install --force-clean build-dir \
       packaging/io.github.starsparklenova.manatee.json
   ```
3. Submit to Flathub by opening a PR against `flathub/flathub` that adds the
   manifest (and `cargo-sources.json`) under a directory named after the app id.

The manifest uses `org.freedesktop.Platform 24.08` and the Rust SDK extension,
with `home`, `removable-media`, GVfs/UDisks and X11/Wayland access.

## Snap

```sh
snapcraft
snap install --dangerous manatee_*.snap
```

Register the name on the Snap Store and push with `snapcraft upload`.

## AppStream

`io.github.starsparklenova.manatee.metainfo.xml` should be installed as
`/usr/share/metainfo/`. Validate it with:

```sh
appstreamcli validate packaging/io.github.starsparklenova.manatee.metainfo.xml
```

## Other channels

- **AlternativeTo** — add Manatee as an alternative to the file managers it is
  compared with, using the icon and a short description.
- **Awesome lists** — open PRs adding Manatee to `awesome-linux`,
  `awesome-rust`, `awesome-egui`, etc.
- **Distro packages** — Fedora/openSUSE/Debian spec files can wrap the release
  tarball the same way `install-online.sh` does.