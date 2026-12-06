#!/usr/bin/env bash
# Builds FFmpeg 7.1 and x264 as static libraries for an Android phone, for
# qassa-media (ffmpeg-sys-next reads them through FFMPEG_DIR).
#
#   scripts/android-ffmpeg.sh <abi> <prefix>
#
# <abi> is arm64-v8a (phones) or x86_64 (the emulator). Needs the Android NDK
# (ANDROID_NDK_HOME or NDK_HOME), git, curl, make and pkg-config. The result is
# <prefix>/include and <prefix>/lib with libav*.a, libsw*.a and libx264.a.
#
# Only what Qassa uses is built: every decoder and demuxer (people add all
# kinds of files), but only the H.264 (x264), AAC, PNG and MJPEG encoders
# and the MP4, M4A, MOV and WAV writers. No programs, no network, no devices.
set -euo pipefail

ABI=${1:?abi: arm64-v8a or x86_64}
PREFIX=$(realpath -m "${2:?prefix}")
API=26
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

NDK=${ANDROID_NDK_HOME:-${NDK_HOME:-}}
[ -d "$NDK" ] || { echo "Set ANDROID_NDK_HOME to the Android NDK" >&2; exit 1; }
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64"
SYSROOT="$TOOLCHAIN/sysroot"

case "$ABI" in
  arm64-v8a) TRIPLE=aarch64-linux-android; ARCH=aarch64; CPU=armv8-a; ASM=() ;;
  # The emulator only: no hand-written assembly (it needs nasm and makes
  # text relocations in a shared library).
  x86_64) TRIPLE=x86_64-linux-android; ARCH=x86_64; CPU=x86-64; ASM=(--disable-asm) ;;
  *) echo "unknown abi $ABI" >&2; exit 1 ;;
esac
CC="$TOOLCHAIN/bin/${TRIPLE}${API}-clang"
CXX="$TOOLCHAIN/bin/${TRIPLE}${API}-clang++"
AR="$TOOLCHAIN/bin/llvm-ar"
RANLIB="$TOOLCHAIN/bin/llvm-ranlib"
STRIP="$TOOLCHAIN/bin/llvm-strip"
NM="$TOOLCHAIN/bin/llvm-nm"
JOBS=$(nproc)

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

echo "== x264 ($X264_BRANCH, $X264_COMMIT) for $ABI"
fetch "$X264_GIT" "$X264_COMMIT" "$WORK/x264" "$X264_BRANCH"
(
  cd "$WORK/x264"
  CC="$CC" AR="$AR" RANLIB="$RANLIB" STRIP="$STRIP" ./configure \
    --prefix="$PREFIX" --host="$TRIPLE" --sysroot="$SYSROOT" \
    --enable-static --enable-pic --disable-cli --disable-opencl \
    --disable-lavf --disable-swscale --disable-ffms --disable-gpac --disable-lsmash \
    "${ASM[@]}"
  make -j"$JOBS"
  make install
)

echo "== FFmpeg $FFMPEG_VERSION ($FFMPEG_COMMIT) for $ABI"
fetch "$FFMPEG_GIT" "$FFMPEG_COMMIT" "$WORK/ffmpeg-$FFMPEG_VERSION" "refs/tags/n$FFMPEG_VERSION"
(
  cd "$WORK/ffmpeg-$FFMPEG_VERSION"
  PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig" PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig" ./configure \
    --prefix="$PREFIX" \
    --target-os=android --arch="$ARCH" --cpu="$CPU" --enable-cross-compile \
    --cc="$CC" --cxx="$CXX" --ar="$AR" --ranlib="$RANLIB" --strip="$STRIP" --nm="$NM" \
    --sysroot="$SYSROOT" --pkg-config=pkg-config --pkg-config-flags=--static \
    --extra-cflags="-I$PREFIX/include -fPIC -O2" --extra-ldflags="-L$PREFIX/lib" \
    --enable-static --disable-shared --enable-pic \
    --enable-gpl --enable-libx264 \
    --disable-programs --disable-doc --disable-debug --disable-network \
    --disable-autodetect --enable-zlib \
    --disable-indevs --disable-outdevs --disable-postproc \
    --disable-encoders --enable-encoder=libx264,aac,png,mjpeg,mpeg4,pcm_s16le,mov_text \
    --disable-muxers --enable-muxer=mp4,ipod,mov,wav,adts,image2 \
    --disable-filters --enable-filter=null,anull,format,aformat,scale,aresample \
    --disable-protocols --enable-protocol=file,pipe \
    --disable-bsfs --enable-bsf=h264_mp4toannexb,hevc_mp4toannexb,aac_adtstoasc,extract_extradata \
    "${ASM[@]}"
  make -j"$JOBS"
  make install
)

echo "== done: $PREFIX"
ls -la "$PREFIX/lib"
