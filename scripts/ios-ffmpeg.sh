#!/usr/bin/env bash
# Builds FFmpeg 7.1 (its LGPL parts only, no x264) as static libraries for iPhone and iPad (or the
# iOS Simulator on an Apple Silicon Mac), for qassa-media (ffmpeg-sys-next
# reads them through FFMPEG_DIR).
#
#   scripts/ios-ffmpeg.sh <sdk> <prefix>
#
# <sdk> is iphoneos (phones and tablets) or iphonesimulator (the Simulator,
# arm64). Runs on a Mac with Xcode. The result is <prefix>/include and
# <prefix>/lib with libav*.a and libsw*.a.
#
# The same choice as scripts/android-ffmpeg.sh: every decoder and demuxer,
# but only the encoders and writers Qassa uses. On top of that, Apple's
# VideoToolbox: H.264 export on the phone's own encoder and hardware
# decoding. There is no x264 here, so the iPhone app holds no GPL code by
# others and can go on the App Store (LICENSE-APPSTORE.md); if VideoToolbox
# ever fails, qassa-media falls back to FFmpeg's own MPEG-4 encoder.
set -euo pipefail

SDK=${1:?sdk: iphoneos or iphonesimulator}
PREFIX=$(python3 -c 'import os,sys; print(os.path.abspath(sys.argv[1]))' "${2:?prefix}")
# The same as bundle > iOS > minimumSystemVersion in tauri.ios.conf.json.
MIN_IOS=14.0
# Both sources are pinned to a commit and checked, so a changed download
# fails the build instead of going into a signed release (and the same
# script always builds the same thing, as F-Droid needs). Updating: change
# a version and its commit together, from `git ls-remote <url> <ref>`.
FFMPEG_VERSION=7.1.1
# The n7.1.1 release tag (FFmpeg's own mirror on GitHub).
FFMPEG_COMMIT=db69d06eeeab4f46da15030a80d539efb4503ca8
FFMPEG_GIT=https://github.com/FFmpeg/FFmpeg.git

case "$SDK" in
  iphoneos) TARGET=arm64-apple-ios$MIN_IOS ;;
  iphonesimulator) TARGET=arm64-apple-ios$MIN_IOS-simulator ;;
  *) echo "unknown sdk $SDK" >&2; exit 1 ;;
esac
SYSROOT=$(xcrun --sdk "$SDK" --show-sdk-path)
CC=$(xcrun --sdk "$SDK" -f clang)
CXX=$(xcrun --sdk "$SDK" -f clang++)
AR=$(xcrun --sdk "$SDK" -f ar)
RANLIB=$(xcrun --sdk "$SDK" -f ranlib)
STRIP=$(xcrun --sdk "$SDK" -f strip)
NM=$(xcrun --sdk "$SDK" -f nm)
FLAGS="-target $TARGET -isysroot $SYSROOT"
JOBS=$(sysctl -n hw.ncpu)

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$PREFIX"

# fetch <url> <commit> <dir> <ref>: that exact commit, or the build stops.
fetch() {
  git init --quiet "$3"
  if git -C "$3" fetch --quiet --depth 1 "$1" "$2"; then
    git -C "$3" checkout --quiet FETCH_HEAD
  else
    # A server that will not hand out a single commit: its branch or tag, then the commit.
    git -C "$3" fetch --quiet "$1" "$4"
    git -C "$3" checkout --quiet "$2"
  fi
  local got
  got=$(git -C "$3" rev-parse HEAD)
  [ "$got" = "$2" ] || { echo "$1: got commit $got, expected $2" >&2; exit 1; }
  echo "$1 at $got"
}

echo "== FFmpeg $FFMPEG_VERSION ($FFMPEG_COMMIT) for $SDK"
fetch "$FFMPEG_GIT" "$FFMPEG_COMMIT" "$WORK/ffmpeg-$FFMPEG_VERSION" "refs/tags/n$FFMPEG_VERSION"
(
  cd "$WORK/ffmpeg-$FFMPEG_VERSION"
  PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig" PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig" ./configure \
    --prefix="$PREFIX" \
    --target-os=darwin --arch=aarch64 --enable-cross-compile \
    --cc="$CC" --cxx="$CXX" --ar="$AR" --ranlib="$RANLIB" --strip="$STRIP" --nm="$NM" \
    --sysroot="$SYSROOT" --pkg-config=pkg-config --pkg-config-flags=--static \
    --extra-cflags="$FLAGS -I$PREFIX/include -O2" --extra-ldflags="$FLAGS -L$PREFIX/lib" \
    --enable-static --disable-shared --enable-pic \
    --disable-programs --disable-doc --disable-debug --disable-network \
    --disable-autodetect --enable-zlib --enable-videotoolbox --enable-audiotoolbox \
    --disable-indevs --disable-outdevs --disable-postproc \
    --disable-encoders --enable-encoder=h264_videotoolbox,aac,png,mjpeg,mpeg4,pcm_s16le,mov_text \
    --disable-muxers --enable-muxer=mp4,ipod,mov,wav,adts,image2 \
    --disable-filters --enable-filter=null,anull,format,aformat,scale,aresample \
    --disable-protocols --enable-protocol=file,pipe \
    --disable-bsfs --enable-bsf=h264_mp4toannexb,hevc_mp4toannexb,aac_adtstoasc,extract_extradata
  # App Store build: FFmpeg's LGPL parts only, no GPL code (see LICENSE-APPSTORE.md).
  grep -q '^#define CONFIG_GPL 0$' config.h || { echo "FFmpeg for iOS must be built without GPL parts" >&2; exit 1; }
  make -j"$JOBS"
  make install
)

echo "== done: $PREFIX"
ls -la "$PREFIX/lib"
