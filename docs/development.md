# Build Qassa from source

For people who want to build or change Qassa. To just use it, see [Install](INSTALL.md).

## Repository layout

```
crates/qassa-timeline   project document, edit operations, undo (no media dependencies)
crates/qassa-media      FFmpeg: probe files, decode video and audio, write MP4
crates/qassa-engine     an open project: edits, preview compositor, captions, audio mixer, export
crates/qassa-speech     speech to timed words with whisper.cpp; model download
crates/qassa-director   the AI director: best moments for shorts, titles and hooks; model download
crates/qassa-matte      background removal: finds the person in each frame (RVM, tract), mask cache
crates/qassa-music      original music per mood, written by code to fit the video length
crates/qassa-think      helper program that runs the language model (llama.cpp) in its own process
crates/qassa-clone      Your voice: consent check, voice copies, read in my voice, change voice
crates/qassa-presenter  Your presenter: face consent and matching, Presenter pack install, lip-sync helper protocol
apps/desktop           Tauri 2 desktop app (React + TypeScript UI in src/, Rust shell in src-tauri/)
```

## Development

Needs Rust (stable), Node 22 with pnpm, and FFmpeg 6 or newer with its development files.

On Ubuntu / Kubuntu 24.04 or newer:

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf clang pkg-config \
  libavcodec-dev libavformat-dev libavutil-dev libswscale-dev libswresample-dev \
  libavfilter-dev libavdevice-dev libasound2-dev cmake ffmpeg
```

On Arch / CachyOS:

```sh
sudo pacman -S --needed webkit2gtk-4.1 gtk3 librsvg patchelf clang cmake pkgconf ffmpeg alsa-lib nodejs pnpm
```

Then:

```sh
cargo test --workspace --exclude qassa-desktop   # engine tests (they call the ffmpeg command to make test clips)
cd apps/desktop && pnpm install && pnpm tauri dev
```


### Tests

```sh
cargo test --workspace --exclude qassa-desktop   # engine tests
cd apps/desktop
pnpm test                                       # interface unit tests (Vitest)
pnpm e2e                                        # end-to-end tests of the real app
```

The end-to-end tests run the real app with stand-ins for the AI models and the
microphone, so they need no downloads:

| Variable | What it does |
|---|---|
| `QASSA_FAKE_SPEECH=1` | Stand-in transcriber instead of Whisper |
| `QASSA_FAKE_THINK=1` | Simple rules instead of the Qwen model (Shorts, Ask Qassa) |
| `QASSA_FAKE_MIC=1` | Records a hum instead of the microphone |
| `QASSA_FAKE_CLONE=1` | Copies of a voice are a hum, with no model download (Your voice) |
| `QASSA_FAKE_PRESENTER=1` | Presenter pack installs in a moment with nothing downloaded; matched lips are drawn as a dark mouth; the consent take is a coloured stand-in clip (Your presenter) |
| `QASSA_FAKE_FACE` | With the above, the stand-in consent take is `blue` or `green` instead of red |
| `QASSA_MODEL_MIRROR` | Replaces `https://huggingface.co/` in the voice models' addresses |
| `QASSA_PROJECTS_DIR` | Use another folder for projects and settings |
| `QASSA_MODELS_DIR` | Use another folder for AI models |
| `QASSA_MATTE_MODEL` | Path to a background-removal model file |
| `QASSA_THINK_HELPER` | Path to another `qassa-think` helper |
| `QASSA_NO_GPU=1` | Keep all AI on the processor |

### Builds with graphics-card AI

Linux and Windows builds use `--features gpu` (Vulkan). That needs the Vulkan headers
and `glslc`: `sudo apt install libvulkan-dev glslc` or
`sudo pacman -S vulkan-headers shaderc`; on Windows, LunarG's Vulkan SDK with
`VULKAN_SDK` set. macOS builds use `--features gpu-metal` (Metal, nothing to install).
`--features gpu-cuda` (with `QASSA_CUDA=1` for the Shorts helper) builds for
NVIDIA's CUDA instead; it needs the CUDA toolkit, and the result needs NVIDIA's
CUDA libraries to start, so it is only a manual test build in CI.
`scripts/helper.mjs` picks the Shorts helper's graphics path the same way
(`QASSA_THINK_BACKEND=vulkan|metal|cuda` to choose by hand, `QASSA_THINK_GPU=0` for none).

### Android (v2.0, in progress)

The Android project is `apps/desktop/src-tauri/gen/android` (made by `tauri android init`,
then given Qassa's icons, permissions, Arabic name and right-to-left support).
`tauri.android.conf.json` turns off what a phone cannot have: the `qassa-think` helper
(no helper programs on Android: Shorts use Quick picks or your own AI key), the updater
and the bundled library resources.

GitHub Actions (`.github/workflows/android.yml`) builds a test APK for phones (arm64)
and the emulator (x86_64) on every push to `claude/android` and on tags. To build it
yourself you need the Android SDK and NDK 27, Java 17 and the Rust targets
`aarch64-linux-android` and `x86_64-linux-android`, then:

```sh
scripts/android-ffmpeg.sh arm64-v8a ~/ff-arm64     # FFmpeg 7.1 + x264, static, for the phone
mkdir -p ~/android-ffmpeg/lib && cp -r ~/ff-arm64/include ~/android-ffmpeg/ && cp -r ~/ff-arm64/lib ~/android-ffmpeg/lib/arm64
export FFMPEG_DIR=~/android-ffmpeg CARGO_NDK_SYSROOT_PATH=$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/sysroot
cd apps/desktop && pnpm tauri android build --debug --apk --target aarch64
```

android.yml also sets the CMake toolchain whisper.cpp needs and copies the NDK's
`libc++_shared.so` into the app; see the workflow for the exact steps.

Both FFmpeg scripts (Android and iOS) fetch FFmpeg and x264 at pinned commits and stop
when a download is not that commit; to update, change the version and its commit
together (`git ls-remote <url> <tag or branch>`). The CI cache key is the script, so a
new pin rebuilds. The phone workflows read the repository by default; only Android's
release job may write (it puts the signed APK on the draft release). Signing secrets are
all or none: some but not all fail the build, and a tag build without them fails rather
than shipping the debug-signed test APK.

What only Android's own side can do is in a small plugin,
`gen/android/app/src/main/java/org/qassa/editor/PhonePlugin.kt`, used from `src/phone.rs`:
asking for the microphone before recording, and copying each finished video into
Movies › Qassa through MediaStore (Android 10 and later), where the gallery and the Files
app show it and where it stays after Qassa is uninstalled. Projects stay in the app's own
folder, which uninstalling deletes; Home says so on Android. Every file picker on a phone
copies the picked file into Qassa's folder before using it (`src/pick.ts` and
`phone_files::local_files`; "Add clips" does the same inside its import). The AI service
key is kept in the `no_backup` folder, and `res/xml/{data_extraction_rules,backup_rules}.xml`
keep it and the sync identity out of backups.

The pairing scanner (`tauri-plugin-barcode-scanner`) uses Google's ML Kit, which needs
Google Play services and is not free software, so an F-Droid build cannot include it as
it is: it would need a flavour with a ZXing-based scanner. When the scanner fails or the
camera is refused, Your devices falls back to typing the nine digits, which always works.
A scanned or typed code never joins at once: Qassa first shows "Join <name>?" and what
will be copied there, and nothing syncs before the person taps Join.

The phone layout (bottom toolbar, panels as bottom sheets, bigger touch targets) is in
`src/phone.css` and applies when `src/platform.ts` sees a phone. To try it on a
computer, add `?phone=1` to the address in `pnpm dev`, or run the smoke test:
`pnpm build && pnpm phone-smoke` (needs Playwright).

### iPhone and iPad (v2.0, in progress)

The Xcode project is `apps/desktop/src-tauri/gen/apple` (made by `tauri ios init` on a Mac,
with Qassa's icon, the English and Arabic name and permission texts in
`qassa-desktop_iOS/{en,ar}.lproj/InfoPlist.strings`). `Info.ios.plist` adds what only the
iPhone app needs: camera, microphone, photo library and local network texts, the Bonjour
name iroh uses on the Wi-Fi (`_irohv1._udp`), and Files app access to Qassa's folder.
`tauri.ios.conf.json` turns off the same things as on Android (helper programs, updater,
bundled library resources) and asks for iOS 14 or newer.

What differs from Android: exports use the phone's own H.264 encoder (VideoToolbox) and
hardware decoding when they work, FFmpeg's MPEG-4 encoder and software decoding when not (no x264 on iOS); "Add clips" opens
Photos and "From Files" opens the Files app; projects and exports live in the app's
Documents folder, which the Files app shows as "On My iPhone › Qassa". Exports go to
Files only for now: no official Tauri plugin saves to Photos or opens the share sheet,
so that needs a small Swift plugin (PHPhotoLibrary add-only, with
NSPhotoLibraryAddUsageDescription in English and Arabic), built and tried on a Mac. The
AI service key is kept in the iOS keychain, not in a file that backups copy.

App Store: the iPhone build contains no third-party GPL code. `scripts/ios-ffmpeg.sh`
builds FFmpeg from its LGPL parts only (no `--enable-gpl`, no x264) and stops if
`CONFIG_GPL` is on; exports use VideoToolbox, falling back to FFmpeg's own MPEG-4 encoder,
and ios.yml fails if x264 ends up in the app. Qassa's own code carries the App Store
permission in `LICENSE-APPSTORE.md` (owner's decision, 2026-12-06). Sync runs only
while Qassa is on the screen (iOS stops an app's networking soon after it leaves), and
Your devices says so.

GitHub Actions (`.github/workflows/ios.yml`) builds on every push to `claude/ios` and on
tags: an unsigned Simulator app and an unsigned phone build (.ipa). With the Apple signing
secrets it also makes a signed .ipa (tags and manual runs) and can send it to TestFlight;
the workflow's header lists the secrets. To build on a Mac yourself (Xcode, `brew install
xcodegen`, the Rust targets `aarch64-apple-ios` and `aarch64-apple-ios-sim`):

```sh
scripts/ios-ffmpeg.sh iphonesimulator ~/ios-ffmpeg/sim     # FFmpeg 7.1 (LGPL parts), static
scripts/ios-cargo-env.sh sim ~/ios-ffmpeg/sim   # Xcode hides shell variables from Cargo: writes ~/.cargo/config.toml
cd apps/desktop && pnpm tauri ios build --debug --target aarch64-sim --no-sign
# or, with the Simulator open: pnpm tauri ios dev
```

### Release builds

```sh
cd apps/desktop
pnpm tauri build            # builds the qassa-think helper first, then AppImage, .deb
```

GitHub Actions (`.github/workflows/build.yml`) runs the tests and makes test
builds for Linux, Windows and macOS on every push to `main`. The Flatpak
manifest is `apps/desktop/flatpak/org.qassa.editor.yml`.

> ⚠️ The GitHub workflow has not run yet (the repository is not on GitHub yet), and the Windows and macOS jobs are untested.
