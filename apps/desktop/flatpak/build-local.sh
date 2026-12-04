#!/usr/bin/env bash
# Builds qassa.flatpak without flatpak-builder or Flathub access (used when the
# build machine cannot reach Flathub). The Qassa binary is built on Ubuntu 24.04
# as usual; FFmpeg 6.1 is rebuilt minimal (x264, no other external libraries)
# into /app/lib so the Flatpak carries no host codecs. Runs against the GNOME
# 50 runtime, which users get from Flathub when installing.
#
# Needs: root (writes /app), Ubuntu deb-src enabled, nasm, libx264-dev, flatpak,
# and a release build at target/release/qassa-desktop (pnpm tauri build).
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
WORK=${WORK:-$(mktemp -d)}
cd "$WORK"
apt-get source --download-only ffmpeg
tar xf ffmpeg_6.1.1.orig.tar.xz
(cd ffmpeg-6.1.1 && ./configure --prefix=/app --enable-gpl --enable-libx264 --enable-shared \
   --disable-static --disable-programs --disable-doc --disable-autodetect --enable-zlib \
 && make -j"$(nproc)" && make install)
cp /usr/lib/x86_64-linux-gnu/libx264.so.164 /app/lib/

D=build/files
install -Dm755 "$ROOT/target/release/qassa-desktop" $D/bin/qassa-desktop
mkdir -p $D/lib && cp -a /app/lib/*.so.* $D/lib/
F="$ROOT/apps/desktop/flatpak"
install -Dm644 "$F/org.qassa.editor.desktop" $D/share/applications/org.qassa.editor.desktop
install -Dm644 "$F/org.qassa.editor.metainfo.xml" $D/share/metainfo/org.qassa.editor.metainfo.xml
install -Dm644 "$F/org.qassa.editor.mime.xml" $D/share/mime/packages/org.qassa.editor.xml
install -Dm644 "$ROOT/apps/desktop/src-tauri/icons/128x128.png" $D/share/icons/hicolor/128x128/apps/org.qassa.editor.png
mkdir -p build/var
printf '[Application]\nname=org.qassa.editor\nruntime=org.gnome.Platform/x86_64/50\nsdk=org.gnome.Sdk/x86_64/50\n' > build/metadata
flatpak build-finish build --command=qassa-desktop --share=ipc --socket=wayland --socket=fallback-x11 \
  --socket=pulseaudio --device=dri --filesystem=home --filesystem=xdg-videos --filesystem=/media --filesystem=/run/media
flatpak build-export repo build
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo repo qassa.flatpak org.qassa.editor
echo "$WORK/qassa.flatpak"
