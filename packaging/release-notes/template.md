<!--
  Release notes template. scripts/release-notes.mjs fills it for a tag:
    {{VERSION}} {{TAG}} {{CHANGELOG}} {{STORE_URL}} and {{URL_*}} (download links).
  Each table row ends with a channel marker (an HTML comment "ch:NAME"). Rows for channels
  listed in RELEASE_SKIP_CHANNELS (comma-separated, e.g. "store,snap") are left
  out, and the store row is left out while QASSA_STORE_URL is not set.
  This comment block is removed from the output.
-->
# Qassa {{VERSION}}

Qassa is a free video editor for content creators, in Arabic and English. Pick your computer below.

| Computer | Where | How to get it |
|---|---|---|
| Windows | winget | Open **Terminal** and type `winget install yasserlhmd.Qassa` <!-- ch:winget -->
| Windows | Microsoft Store | Open the [Microsoft Store page]({{STORE_URL}}) and click **Get** <!-- ch:store -->
| Windows | Installer | Download [the installer (.exe)]({{URL_EXE}}) and double-click it ([.msi]({{URL_MSI}}) for companies) <!-- ch:exe -->
| macOS (M1 or newer) | Homebrew | Open **Terminal** and type `brew tap yasserlhmd/qassa` then `brew install --cask qassa` <!-- ch:brew -->
| macOS (M1 or newer) | Disk image | Download [the .dmg]({{URL_DMG}}), drag Qassa to Applications. First time: open it, then go to **System Settings → Privacy & Security** and click **Open Anyway** (Qassa is not signed by Apple yet) <!-- ch:dmg -->
| Linux (any) | AppImage | Download [the AppImage]({{URL_APPIMAGE}}), allow it to run as a program (right-click → Properties), double-click it <!-- ch:appimage -->
| Ubuntu 24.04 | .deb | Download [the .deb]({{URL_DEB}}) and open it, or type `sudo apt install ./{{FILE_DEB}}` <!-- ch:deb -->
| Fedora | .rpm | Download [the .rpm]({{URL_RPM}}) and type `sudo dnf install ./{{FILE_RPM}}` <!-- ch:rpm -->
| Linux (any) | Snap | Type `sudo snap install qassa` or find Qassa in the Ubuntu App Center <!-- ch:snap -->
| Arch Linux | AUR | Type `yay -S qassa-bin` <!-- ch:aur -->
| Linux (any) | Flatpak | Type `flatpak remote-add --user --if-not-exists qassa https://yasserlhmd.github.io/Qassa/flatpak/qassa.flatpakrepo` then `flatpak install --user qassa io.github.yasserlhmd.Qassa` <!-- ch:flatpak -->

Qassa updates itself when a new version is out.

Not sure which to pick? Go to **https://yasserlhmd.github.io/Qassa/**: it picks the right download for your computer. To check a download, compare it with `SHA256SUMS.txt` below.

## What's new

{{CHANGELOG}}
