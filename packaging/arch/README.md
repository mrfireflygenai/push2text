# Push2Text for Arch Linux

This directory contains Arch Linux packaging and documentation for Push2Text.

There are two ways to install Push2Text on Arch Linux:

1. **Prebuilt package from GitHub Releases** — `push2text-<pkgver>-<pkgrel>-x86_64.pkg.tar.zst`,
   built from source on Arch Linux in GitHub Actions (`build-arch` job in
   `.github/workflows/release.yml`). Install it with `pacman -U`.
2. **AUR package `push2text-bin`** — the `PKGBUILD` in this directory, which
   repacks the official prebuilt Linux `.deb` from GitHub Releases.

The existing Ubuntu/Debian `.deb` and `.AppImage` release assets are still
built and published unchanged alongside the Arch Linux package.

## Files

* `PKGBUILD` — AUR package `push2text-bin` (repacks the official `.deb`).
* `.SRCINFO` — AUR metadata (regenerate with `makepkg --printsrcinfo > .SRCINFO`).
* `Push2Text.desktop` — desktop entry with English/Russian localization.
* `../../scripts/package_arch.sh` — builds the source-compiled Arch package
  `push2text-<pkgver>-<pkgrel>-x86_64.pkg.tar.zst` on Arch Linux.

## Package layout

| Path | Purpose |
| --- | --- |
| `/usr/bin/push2text-desktop` | Main Tauri desktop binary (`--toggle`, `--minimized`, `--version`) |
| `/usr/lib/push2text/libonnxruntime.so` | Bundled ONNX Runtime (auto-discovered by the app) |
| `/usr/lib/Push2Text/gstreamer-1.0/libgsttauriasset.so` | Tauri asset GStreamer plugin |
| `/usr/share/push2text/models/` | GigaAM-Dev ONNX RNN-T (`asr/`) and Silero VAD (`vad/`) models |
| `/usr/share/applications/Push2Text.desktop` | Desktop entry |
| `/usr/share/icons/hicolor/*/apps/push2text-desktop.png` | Application icons |
| `/usr/share/licenses/push2text/` | `LICENSE` and `THIRD_PARTY_LICENSES.txt` |
| `/usr/share/doc/push2text/apparmor-push2text` | Optional AppArmor profile (`deny network`) |

## Dependencies

Hard dependencies: `webkit2gtk-4.1`, `gtk3`, `libayatana-appindicator`,
`alsa-lib`.

Optional dependencies:

* `pipewire` — preferred Linux audio backend (`pw-record`, `pw-play`);
  `cpal`/ALSA is used as a fallback.
* `libpulse` — `pactl` for enumerating PipeWire/PulseAudio sources.
* `wl-clipboard`, `ydotool`, `wtype` — Wayland clipboard and paste support.
* `apparmor` — optional kernel-level confinement profile.

X11 global hotkeys and `Ctrl+V` paste work out of the box with XWayland/X11.
On Wayland, bind an OS shortcut to `push2text-desktop --toggle` and install
`wl-clipboard` plus `ydotool` (or `wtype`).

## Install the prebuilt Arch package from GitHub Releases

Download `push2text-<pkgver>-<pkgrel>-x86_64.pkg.tar.zst` from the
[latest GitHub Release](https://github.com/mrfireflygenai/push2text/releases/latest)
and verify it against the release `SHA256SUMS.txt`, then install:

```bash
sudo pacman -U push2text-0.3.1-1-x86_64.pkg.tar.zst
```

For example, for `v0.3.1`:

```bash
curl -LO https://github.com/mrfireflygenai/push2text/releases/download/v0.3.1/push2text-0.3.1-1-x86_64.pkg.tar.zst
sudo pacman -U push2text-0.3.1-1-x86_64.pkg.tar.zst
```

## Build the Arch package locally

On Arch Linux, install the build dependencies:

```bash
sudo pacman -S --needed base-devel rust nodejs npm pkgconf \
  webkit2gtk-4.1 gtk3 libayatana-appindicator librsvg alsa-lib libx11 libxtst
```

Then, from the repository root, build the package with the same script used
by CI:

```bash
./scripts/package_arch.sh \
  --models-dir ./models \
  --ort-lib /path/to/libonnxruntime.so \
  --gst-plugin /path/to/libgsttauriasset.so \
  --output-dir ./dist-arch
```

The resulting package is written to
`dist-arch/push2text-<pkgver>-<pkgrel>-x86_64.pkg.tar.zst` and includes the
models, ONNX Runtime, desktop entry, icons, licenses and optional AppArmor
profile. The script reads the application version from
`apps/desktop/package.json`; use `--pkgrel N` to bump the Arch package release.

## AUR package (`push2text-bin`)

From this directory on Arch Linux:

```bash
# Build the package (downloads the official v0.3.1 release .deb and verifies SHA-256)
makepkg -si

# Or build only:
makepkg
sudo pacman -U push2text-bin-0.3.1-1-x86_64.pkg.tar.zst
```

The build downloads the official release artifact from:

```text
https://github.com/mrfireflygenai/push2text/releases/download/v0.3.1/Push2Text_0.3.1_amd64.deb
```

To validate the metadata without building:

```bash
namcap PKGBUILD
makepkg --printsrcinfo > .SRCINFO
```

## Optional AppArmor confinement

```bash
sudo install -Dm644 /usr/share/doc/push2text/apparmor-push2text \
  /etc/apparmor.d/usr.bin.push2text-desktop
sudo apparmor_parser -r /etc/apparmor.d/usr.bin.push2text-desktop
```

The profile denies `inet`, `inet6`, `raw` and `packet` sockets at the kernel
level while allowing local Unix sockets, audio, display and clipboard helpers.

## Publishing to the AUR

1. Create the AUR repository `ssh://aur@aur.archlinux.org/push2text-bin.git`
   (the `push2text-bin` name must not already exist on the AUR).
2. Copy `PKGBUILD`, `.SRCINFO` and `Push2Text.desktop` into it.
3. Commit and push:

```bash
git init
git add PKGBUILD .SRCINFO Push2Text.desktop
git commit -m "Initial upload: push2text-bin 0.3.1-1"
git remote add aur ssh://aur@aur.archlinux.org/push2text-bin.git
git push aur master
```

## Updating for a new release

When upstream publishes a new tag (for example `v0.3.1`):

1. Update `pkgver` and `pkgrel=1` in `PKGBUILD` (the AUR `-bin` package).
2. Update `provides=("push2text=${pkgver}")` and the version inside `source`
   (automatic via `${pkgver}`).
3. Refresh `sha256sums`:

```bash
updpkgsums
```

4. Regenerate AUR metadata and verify locally:

```bash
makepkg --printsrcinfo > .SRCINFO
namcap PKGBUILD
makepkg -si
```

5. Commit both `PKGBUILD` and `.SRCINFO` to the AUR repository.
6. For the prebuilt GitHub Release package, bump the version in
   `apps/desktop/package.json` and `apps/desktop/src-tauri/tauri.conf.json`;
   the `build-arch` CI job will then publish the new
   `push2text-<pkgver>-1-x86_64.pkg.tar.zst` automatically on the next `v*` tag.

The release `.deb` checksum can be independently verified against
`SHA256SUMS.txt` on the GitHub Release page:

```bash
sha256sum Push2Text_0.3.1_amd64.deb
grep Push2Text_0.3.1_amd64.deb SHA256SUMS.txt
# 146708d34cd1003f0e945587d7b9730f2828a5306723e540ff74fc724de50452
```
