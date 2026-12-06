#!/usr/bin/env bash
# Builds FFmpeg 7.1 and x264 as static libraries for iPhone and iPad (or the
# iOS Simulator on an Apple Silicon Mac), for qassa-media (ffmpeg-sys-next
# reads them through FFMPEG_DIR).
#
#   scripts/ios-ffmpeg.sh <sdk> <prefix>
#
# <sdk> is iphoneos (phones and tablets) or iphonesimulator (the Simulator,
# arm64). Runs on a Mac with Xcode. The result is <prefix>/include and
# <prefix>/lib with libav*.a, libsw*.a and libx264.a.
#
# The same choice as scripts/android-ffmpeg.sh: every decoder and demuxer,
# but only the encoders and writers Qassa uses. On top of that, Apple's
# VideoToolbox: H.264 export on the phone's own encoder and hardware
# decoding (qassa-media tries them first and falls back to x264 and software
# decoding when they fail).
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
# x264 has no releases: a commit on its stable branch.
X264_BRANCH=stable
X264_COMMIT=31e19f92f00c7003fa115047ce50978bc98c3a0d
X264_GIT=https://code.videolan.org/videolan/x264.git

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

echo "== x264 ($X264_BRANCH, $X264_COMMIT) for $SDK"
fetch "$X264_GIT" "$X264_COMMIT" "$WORK/x264" "$X264_BRANCH"
(
  cd "$WORK/x264"
  CC="$CC" AS="$CC" AR="$AR" RANLIB="$RANLIB" STRIP="$STRIP" ./configure \
    --prefix="$PREFIX" --host=aarch64-apple-darwin --sysroot="$SYSROOT" \
    --extra-cflags="$FLAGS" --extra-asflags="$FLAGS" --extra-ldflags="$FLAGS" \
    --enable-static --enable-pic --disable-cli --disable-opencl \
    --disable-lavf --disable-swscale --disable-ffms --disable-gpac --disable-lsmash
  make -j"$JOBS"
  make install
)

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
    --enable-gpl --enable-libx264 \
    --disable-programs --disable-doc --disable-debug --disable-network \
    --disable-autodetect --enable-zlib --enable-videotoolbox --enable-audiotoolbox \
    --disable-indevs --disable-outdevs --disable-postproc \
    --disable-encoders --enable-encoder=libx264,h264_videotoolbox,aac,png,mjpeg,mpeg4,pcm_s16le,mov_text \
    --disable-muxers --enable-muxer=mp4,ipod,mov,wav,adts,image2 \
    --disable-filters --enable-filter=null,anull,format,aformat,scale,aresample \
    --disable-protocols --enable-protocol=file,pipe \
    --disable-bsfs --enable-bsf=h264_mp4toannexb,hevc_mp4toannexb,aac_adtstoasc,extract_extradata
  make -j"$JOBS"
  make install
)

echo "== done: $PREFIX"
ls -la "$PREFIX/lib"
