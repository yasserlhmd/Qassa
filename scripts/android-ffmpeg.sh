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
FFMPEG_VERSION=7.1.1
# x264 has no releases: its stable branch, whose commit is printed below.
X264_BRANCH=stable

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

echo "== x264 ($X264_BRANCH) for $ABI"
git clone --quiet --depth 1 --branch "$X264_BRANCH" https://code.videolan.org/videolan/x264.git "$WORK/x264"
echo "x264 commit: $(git -C "$WORK/x264" rev-parse HEAD)"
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

echo "== FFmpeg $FFMPEG_VERSION for $ABI"
curl -fsSL "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz" -o "$WORK/ffmpeg.tar.xz"
tar -xJf "$WORK/ffmpeg.tar.xz" -C "$WORK"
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
