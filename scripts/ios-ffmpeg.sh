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
FFMPEG_VERSION=7.1.1
# x264 has no releases: its stable branch, whose commit is printed below.
X264_BRANCH=stable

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

echo "== x264 ($X264_BRANCH) for $SDK"
git clone --quiet --depth 1 --branch "$X264_BRANCH" https://code.videolan.org/videolan/x264.git "$WORK/x264"
echo "x264 commit: $(git -C "$WORK/x264" rev-parse HEAD)"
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

echo "== FFmpeg $FFMPEG_VERSION for $SDK"
curl -fsSL "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz" -o "$WORK/ffmpeg.tar.xz"
tar -xJf "$WORK/ffmpeg.tar.xz" -C "$WORK"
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
