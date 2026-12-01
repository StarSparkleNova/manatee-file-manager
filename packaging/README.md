# Packaging

Files here let Manatee be distributed through the usual Linux channels. They
are kept in-tree so a release can be packaged without extra tooling.

## Contents

| File | Purpose |
| --- | --- |
| `PKGBUILD.bin` | Arch Linux **AUR** package using the prebuilt release binary (`manatee-bin`) |
| `PKGBUILD.git` | Arch Linux **AUR** package built from source (`manatee-git`) |
| `snapcraft.yaml` | **Snap** build recipe |

## AUR

Copy the appropriate file to a new AUR repo and push it:

```sh
git clone ssh://aur.archlinux.org/manatee-bin.git
cp packaging/PKGBUILD.bin manatee-bin/PKGBUILD
cd manatee-bin
makepkg --printsrcinfo > .SRCINFO
git add PKGBUILD .SRCINFO
git commit -m "manatee-bin 0.1.3"
git push
```

Repeat with `manatee-git` and `PKGBUILD.git` for the source build. Test locally
with `makepkg -si` before pushing.

## Snap

```sh
snapcraft
snap install --dangerous manatee_*.snap
```

Register the name on the Snap Store and push with `snapcraft upload`.

## Other channels

- **AlternativeTo** — add Manatee as an alternative to the file managers it is
  compared with, using the icon and a short description.
- **Awesome lists** — open PRs adding Manatee to `awesome-linux`,
  `awesome-rust`, `awesome-egui`, etc.
- **Distro packages** — Fedora/openSUSE/Debian spec files can wrap the release
  tarball the same way `install-online.sh` does.