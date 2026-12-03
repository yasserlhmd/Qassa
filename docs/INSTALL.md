# Installing Sard (test builds)

## Linux: Flatpak (recommended once available)

Works on Kubuntu, CachyOS and any distro with Flatpak. FFmpeg is included.

1. Make sure Flatpak and Flathub are set up (one time):
   - Kubuntu: `sudo apt install flatpak plasma-discover-backend-flatpak`, then
     `flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo`, then log out and in.
   - CachyOS: `sudo pacman -S --needed flatpak` (Flathub is added automatically).
2. Download the `.flatpak` file (for now `sard-0.1.0.flatpak` from the project files; later from
   GitHub, Actions, the newest "Build" run, Artifacts).
3. Install it: double-click it (Discover opens), or run
   `flatpak install --user ./sard-0.1.0.flatpak`
   Flatpak downloads the GNOME runtime it needs the first time (about 1 GB, once).
4. Start Sard from the app menu, or `flatpak run org.sard.editor`.

Update: install the newer `sard.flatpak` the same way. Remove: `flatpak uninstall org.sard.editor`.

## Linux: AppImage (no install)

1. Download `Sard_0.1.0_amd64.AppImage`.
2. `chmod +x Sard_0.1.0_amd64.AppImage && ./Sard_0.1.0_amd64.AppImage`
   (or in Dolphin: right-click, Properties, Permissions, tick "Is executable", then double-click).
3. If it says FUSE is missing: Kubuntu `sudo apt install libfuse2t64`, CachyOS `sudo pacman -S fuse2`.

## Linux: .deb (Kubuntu / Ubuntu 24.04 only)

`sudo apt install ./Sard_0.1.0_amd64.deb`

## Windows

Download `Sard_0.1.0_x64-setup.exe` from the build's Artifacts and run it.
Windows may warn about an unknown publisher (the test builds are not signed):
click "More info", then "Run anyway".

## macOS (Apple Silicon, experimental)

Open `Sard-macos-arm64.dmg` and drag Sard to Applications. The test build is not
signed by Apple, so the first time right-click Sard, choose Open, then Open again.

## If something goes wrong

- Blank window on Linux: start it with `WEBKIT_DISABLE_DMABUF_RENDERER=1` (Sard already sets
  this unless you override it); if still blank, also try `GDK_BACKEND=x11`.
- No sound: check the system output device; Sard uses the default one.
- Run it from a terminal and send the text it prints.
