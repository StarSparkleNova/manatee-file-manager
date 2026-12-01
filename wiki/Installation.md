# Installation

## One-line install (recommended)

Downloads the correct build for your architecture and installs it, its icons and its desktop entry into `~/.local`:

```sh
curl -fsSL https://raw.githubusercontent.com/StarSparkleNova/manatee-file-manager/master/install-online.sh | sh
```

System-wide install:

```sh
curl -fsSL https://raw.githubusercontent.com/StarSparkleNova/manatee-file-manager/master/install-online.sh | PREFIX=/usr/local sh
```

Pin a version:

```sh
VERSION=v0.1.1 sh install-online.sh
```

## Manual install from a release

1. Download `manatee-x86_64-unknown-linux-gnu.tar.gz` (or `aarch64`) from the [releases page](https://github.com/StarSparkleNova/manatee-file-manager/releases).
2. Unpack it:
   ```sh
   tar -xzf manatee-x86_64-unknown-linux-gnu.tar.gz
   cd manatee-x86_64-unknown-linux-gnu
   ```
3. Copy the binary somewhere on your `PATH`:
   ```sh
   mkdir -p ~/.local/bin
   cp manatee ~/.local/bin/
   ```
4. (Optional) Install the icon and desktop entry:
   ```sh
   for s in 16 24 32 48 64 128 256 512; do
     install -Dm644 icons/${s}x${s}/apps/manatee.png \
       ~/.local/share/icons/hicolor/${s}x${s}/apps/manatee.png
   done
   install -Dm644 manatee.desktop ~/.local/share/applications/manatee.desktop
   update-desktop-database ~/.local/share/applications
   ```

## Build from source

Requires a recent stable Rust toolchain and the Linux desktop development libraries. On Fedora:

```sh
sudo dnf install rust cargo gcc pkg-config \
    libxkbcommon-devel wayland-devel mesa-libGL-devel
```

Then:

```sh
git clone https://github.com/StarSparkleNova/manatee-file-manager.git
cd manatee-file-manager
cargo build --release
./target/release/manatee
```

Run the tests with `cargo test`.

## Make it the default file manager

```sh
xdg-mime default manatee.desktop inode/directory
update-desktop-database ~/.local/share/applications
```

Or pick it in your desktop's *Default Applications* / *Preferred Applications* settings.