# Releasing Qassa

This folder has everything needed to put Qassa on GitHub Releases and on the free
stores and package managers. CI does the building; a few steps are by hand
because they need your own accounts.

**Rule of thumb:** CI never publishes anything for you. It makes a **draft**
release and ready-to-submit files. You check them, then click Publish or send
them in.

## How a release goes

1. **Bump the version** in `apps/desktop/src-tauri/tauri.conf.json` (and, to keep
   them in step, `apps/desktop/package.json` and `version` in the root
   `Cargo.toml`). Rename `## [Unreleased]` in `CHANGELOG.md` to
   `## [0.2.0] - 2027-01-10` and start a new empty `## [Unreleased]` above it.
2. **Tag and push:** `git tag v0.2.0 && git push origin v0.2.0`.
   (Or Actions → Release → Run workflow.) The tag must match the version in
   `tauri.conf.json`; the workflow stops if it doesn't.
3. **`release.yml` builds** Windows (.exe, .msi), macOS (.dmg, update file) and
   Linux (.AppImage, .deb, .rpm), and makes a **draft** release with the notes,
   `SHA256SUMS.txt` and `latest.json` (the update info). It also leaves these on
   the workflow run, under **Artifacts**:
   - `channel-manifests`: winget, Homebrew, AUR, snap and Flatpak files, already
     filled with this version and checksums;
   - `qassa-snap`: the .snap for the Snap Store;
   - `qassa-msix-store`: the .msix for the Microsoft Store (once set up, below).
4. **Check the draft** at github.com/yasserlhmd/Qassa/releases: try a download or
   two, read the notes. Then click **Publish release**.
5. **Publishing runs `pages.yml`**: it rebuilds Qassa's own Flatpak repository
   and the download site at https://yasserlhmd.github.io/Qassa/.
6. **Send the new version to the stores** (steps per channel below), using the
   files from `channel-manifests`.

Once a release is published, apps that already have Qassa see the update
(see "Self-update" below for what still has to be done in the app).

## What each file is

| File | What it is |
|---|---|
| `release-notes/template.md` | The release notes: a table of every way to get Qassa, one line about updates, then the CHANGELOG section. |
| `../scripts/release-notes.mjs` | Fills the template for a tag: `node scripts/release-notes.mjs v0.2.0`. |
| `../scripts/release-assets.mjs` | Release file names in one place; renames the bundles, writes `SHA256SUMS.txt`, `latest.json`, and fills the channel files below. |
| `../.github/workflows/release.yml` | Tag `v*` or by hand → builds everything → **draft** release. |
| `../.github/workflows/pages.yml` | On publish → download site + own Flatpak repository on GitHub Pages. |
| `../.github/workflows/docker.yml` | By hand only, for later: Docker image of the command line (TODO, see Docker). |
| `winget/*.yaml` | winget manifests (version, installer, en-US locale) with `{{placeholders}}`. |
| `homebrew/qassa.rb` | Homebrew cask for our own tap `yasserlhmd/qassa`. |
| `snap/snapcraft.yaml` | Snap built from the release .deb. |
| `aur/PKGBUILD`, `aur/.SRCINFO` | AUR package `qassa-bin`, from the release .deb. |
| `flatpak/io.github.yasserlhmd.Qassa.yml` | Flatpak manifest for **our own** repository (not Flathub). |
| `flatpak/io.github.yasserlhmd.Qassa.metainfo.xml`, `.desktop` | App info and menu entry for that Flatpak. |
| `flatpak/qassa.flatpakrepo`, `io.github.yasserlhmd.Qassa.flatpakref` | What users add / click; `pages.yml` fills in the public key. |
| `msix/AppxManifest.xml`, `msix/build-msix.ps1` | Microsoft Store package (MSIX) and the script that builds it. |
| `docker/Dockerfile` | Headless `qassa` command line image (TODO: `qassa-cli` doesn't exist yet). |
| `appimagehub/Qassa` | The one-line file for the AppImageHub listing. |
| `../site/` | The download page (English/Arabic, picks the right download). |

The `{{UPPER_CASE}}` placeholders are filled by `release-assets.mjs manifests`; you
never edit them by hand. To fill them on your own computer from downloaded release
files: `node scripts/release-assets.mjs manifests <folder-with-files> v0.2.0 out/`.

## Accounts you create yourself

All free. Nobody else can do these for you.

| For | Account | Where |
|---|---|---|
| Microsoft Store | **Microsoft Partner Center**, individual developer (free for individuals) | https://storedeveloper.microsoft.com |
| Snap Store | **Ubuntu One** account, then register the name `qassa` | https://snapcraft.io/account |
| AUR | **AUR account** with your SSH public key | https://aur.archlinux.org/register |
| winget, Homebrew tap, AppImageHub | Your GitHub account is enough | |

## One-time setup in the GitHub repository

Settings → Secrets and variables → Actions.

| Name | Kind | What for | How to make it |
|---|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | secret | Signs update files so the app trusts them | `pnpm tauri signer generate -w ~/.tauri/qassa.key` in `apps/desktop`; paste the private key file's contents. **Back it up**: lose it and existing installs can't update. |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | secret | The password you gave it (leave unset if none) | |
| `FLATPAK_GPG_PRIVATE_KEY` | secret | Signs our Flatpak repository | See "Flatpak" below. |
| `QASSA_STORE_URL` | variable | Store link in the release notes (the row is hidden until set) | From Partner Center once the app is live. Also put it in `STORE_URL` in `site/app.js`. |
| `RELEASE_SKIP_CHANNELS` | variable | Hide rows for channels not live yet, e.g. `snap,aur,brew,winget,flatpak` | Remove names as each goes live. |
| `MSIX_IDENTITY_NAME`, `MSIX_PUBLISHER`, `MSIX_PUBLISHER_DISPLAY_NAME` | variables | Builds the .msix | Partner Center → your app → Product identity. |

And: Settings → Pages → Source: **Deploy from a branch** → `gh-pages` / `(root)`
(the branch appears after the first `pages.yml` run; run it once by hand).

**Tip for the first release:** set `RELEASE_SKIP_CHANNELS` to
`store,winget,brew,snap,aur,flatpak` so the notes only list the downloads that
exist on day one; remove each name once that channel works.

## Per channel

### GitHub Releases (.exe, .msi, .dmg, .AppImage, .deb, .rpm)
Automatic: `release.yml` → draft → you click **Publish release**.

### Windows: winget
First time and every release (winget has no auto-update for us yet):
1. Fork https://github.com/microsoft/winget-pkgs.
2. Take the three files from `channel-manifests/winget/` and put them in
   `manifests/y/yasserlhmd/Qassa/<version>/` in your fork.
3. Check them on a Windows PC: `winget validate <that folder>` and
   `winget install --manifest <that folder>`.
4. Open a pull request. A bot tests it; a moderator merges it (a few days the
   first time). Users then: `winget install yasserlhmd.Qassa`.
   Alternative for later releases: `wingetcreate update yasserlhmd.Qassa -u <exe-url> <msi-url> -v <version> --submit`.

### Windows: Microsoft Store (MSIX)
1. Partner Center → Apps and games → **New product** → MSIX or PWA app →
   reserve the name **Qassa**.
2. Product identity page: copy `Package/Identity/Name`,
   `Package/Identity/Publisher` (starts with `CN=`) and
   `PublisherDisplayName` into the three `MSIX_*` repository variables.
3. Run the release again (or tag the next one): the run now has a
   `qassa-msix-store` artifact with `Qassa_<version>_x64.msix`.
4. Partner Center → your app → **Start your submission**: pricing **Free**,
   properties (category Photo & video), age rating questionnaire, store listing
   (English + Arabic text and screenshots), packages: upload the .msix.
   Declare `runFullTrust` (a normal desktop app). Submit; review takes a few days.
5. When it's live, set `QASSA_STORE_URL` and `STORE_URL` in `site/app.js`.

Notes: the .msix is unsigned on purpose; the Store signs it. The Store updates
Store installs itself, so the app's own updater must be off in the Store build
(see Self-update). WebView2 is built into Windows 11 and almost all Windows 10.
If MSIX gives trouble, Partner Center also accepts the plain .msi/.exe
("EXE or MSI app"); then submit the installer URL from the release instead.

### macOS: Homebrew (our own tap)
First time:
1. Create a public GitHub repository named **`homebrew-qassa`** under
   `yasserlhmd` (the `homebrew-` prefix is what makes `brew tap yasserlhmd/qassa` work).
2. Add `Casks/qassa.rb` from `channel-manifests/homebrew/Casks/qassa.rb`, commit, push.
3. Test on a Mac: `brew tap yasserlhmd/qassa && brew install --cask qassa`.

Every release: replace `Casks/qassa.rb` with the new filled file and push.
The cask is for Apple Silicon (M1 or newer) only, like the .dmg. The app is
unsigned; the cask removes the download flag so it opens without "Open Anyway".

### Linux: AppImage, .deb, .rpm
Automatic, on the release. The .deb and .rpm are built on Ubuntu 24.04 and use
the system's FFmpeg 6.1, so the .deb is for Ubuntu 24.04 (and relatives); the
.rpm needs a Fedora with FFmpeg 6 libraries (`libavcodec.so.60`) and may need
the RPM Fusion `ffmpeg-libs`. The AppImage carries its own libraries and is the
one to recommend.

### Linux: Snap Store
First time:
1. `sudo snap install snapcraft --classic`, then `snapcraft login`.
2. `snapcraft register qassa`.
3. Download the `qassa-snap` artifact from the release run, unzip it, then
   `snapcraft upload --release=edge qassa_<version>_amd64.snap`.
4. Try it: `sudo snap install qassa --edge`. When happy:
   `snapcraft release qassa <revision> stable`.
5. On snapcraft.io → your snap → Listing: add the description, screenshots,
   icon, and the Arabic text.

Every release: steps 3–4. (To automate later: `snapcraft export-login` →
secret `SNAPCRAFT_STORE_CREDENTIALS` and an upload step; left out so nothing
is published without you.)

### Linux: AUR (`qassa-appimage`, recommended, and `qassa-bin`)
Publish **`qassa-appimage`** first: it wraps the AppImage, which carries its own
FFmpeg, so it keeps working whatever FFmpeg version Arch moves to. Same steps as
below with `qassa-appimage` in place of `qassa-bin` and the files from
`channel-manifests/aur-appimage/`. Its `qassa` launcher sets `QASSA_NO_UPDATE=1`
so the app leaves updating to pacman.

`qassa-bin` (from the .deb, smaller) needs FFmpeg 6.1 libraries; the AUR has
`ffmpeg6.1`, which compiles FFmpeg on the user's machine. Publish it only if
people ask for it.

First time:
1. Make the AUR account and add your SSH key (above).
2. `git clone ssh://aur@aur.archlinux.org/qassa-bin.git` (an empty repo is fine).
3. Copy `PKGBUILD` and `.SRCINFO` from `channel-manifests/aur/` into it.
4. On an Arch machine: `makepkg -si` to test, then `makepkg --printsrcinfo > .SRCINFO`.
5. `git add PKGBUILD .SRCINFO && git commit -m "qassa-bin <version>" && git push`.

Every release: steps 3–5.

**Check FFmpeg first.** The .deb is built against FFmpeg 6.1 (`libavcodec.so.60`)
and Arch's `ffmpeg` is 7.x. The PKGBUILD depends on `ffmpeg6.1`; make sure such a
package exists (official repos or AUR) and that `ldd /usr/bin/qassa-desktop`
shows no "not found" before the first push. If there is no such package, two ways out:
make the AUR package from the AppImage instead (it carries its own FFmpeg), or
build the Linux release against a bundled FFmpeg.

### Linux: Qassa's own Flatpak repository (GitHub Pages)
This is **our** repository at https://yasserlhmd.github.io/Qassa/flatpak/, not
Flathub. (A Flathub submission is yours to write; nothing here is for Flathub.)

First time, make a signing key (no passphrase, so CI can use it) on your computer:

```sh
gpg --quick-gen-key "Qassa Flatpak <your-email>" ed25519 sign never   # press Enter twice for no passphrase
gpg --armor --export-secret-keys "Qassa Flatpak" > qassa-flatpak.key  # paste into FLATPAK_GPG_PRIVATE_KEY
```

Keep a backup of `qassa-flatpak.key` somewhere safe and then delete the file.
Then Actions → Pages → Run workflow with **flatpak** ticked (after the first
release is published). It builds the app with `flatpak-builder`, signs the
repository, and publishes it with `qassa.flatpakrepo`.

Users:
```sh
flatpak remote-add --user --if-not-exists qassa https://yasserlhmd.github.io/Qassa/flatpak/qassa.flatpakrepo
flatpak install --user qassa io.github.yasserlhmd.Qassa
```
The GNOME runtime comes from Flathub automatically (`RuntimeRepo=`).
Updates: `flatpak update`, and software centres (GNOME Software, Discover) do it.
Every release: automatic when you publish. GitHub Pages sites should stay under
1 GB; the repository keeps only the newest build, so that is plenty.

### Linux: AppImageHub
First time only (it follows the newest GitHub release by itself):
1. Fork https://github.com/AppImage/appimage.github.io.
2. Copy `appimagehub/Qassa` to `data/Qassa` in your fork (one line: the GitHub URL).
3. Open a pull request; their CI downloads the AppImage and checks it starts.
   If it asks for AppStream metadata, the file is
   `flatpak/io.github.yasserlhmd.Qassa.metainfo.xml` (the AppImage would need it
   inside at `usr/share/metainfo/`).

### Download site
`site/` is published by `pages.yml` on every publish and on site changes to
`main`. It finds the newest release through GitHub's public API (no trackers,
no cookies); if that fails, buttons go to the releases page.

### Self-update (Tauri updater)
CI already does its half: when `TAURI_SIGNING_PRIVATE_KEY` is set, it signs the
Windows installer, the macOS app and the AppImage, and attaches `latest.json`.
Drafts are not "latest", so only published releases reach users.

**The app half is not in the code yet** (it changes `Cargo.toml`/`Cargo.lock`
and the app, so it belongs in its own change and needs a real build to test):
1. `apps/desktop/src-tauri/Cargo.toml`: add `tauri-plugin-updater = "2"` and
   `tauri-plugin-process = "2"`; in `lib.rs`:
   `.plugin(tauri_plugin_updater::Builder::new().build())` and
   `.plugin(tauri_plugin_process::init())`.
2. `tauri.conf.json`:
   ```json
   "plugins": {
     "updater": {
       "pubkey": "<contents of ~/.tauri/qassa.key.pub>",
       "endpoints": ["https://github.com/yasserlhmd/Qassa/releases/latest/download/latest.json"]
     }
   }
   ```
3. `capabilities/default.json`: add `"updater:default"` and `"process:allow-restart"`.
4. Frontend: `pnpm add @tauri-apps/plugin-updater @tauri-apps/plugin-process`;
   on start, `check()` → if an update is there, ask, `downloadAndInstall()`, `relaunch()`.
5. Turn the check **off** where a store updates Qassa instead: Microsoft Store
   (MSIX), Snap, Flatpak, AUR, Homebrew (the cask says `auto_updates true`, so
   either way is fine there), and .deb/.rpm (the Tauri updater can't replace
   those on Linux; only the AppImage). A simple rule: on Linux check only when
   the `APPIMAGE` environment variable is set; on Windows skip when running
   from the Store package.

### Docker (later)
`docker/Dockerfile` and `.github/workflows/docker.yml` are ready for a future
headless `qassa` command line (`crates/qassa-cli`, a binary called `qassa`).
**TODO:** the crate doesn't exist, so the workflow only runs by hand and stops
with a message. When the crate is there: build locally with
`docker build -f packaging/docker/Dockerfile -t qassa .`, then add the tag
trigger described at the top of `docker.yml`. Images go to
`ghcr.io/yasserlhmd/qassa`; make the package public in its GitHub settings.
