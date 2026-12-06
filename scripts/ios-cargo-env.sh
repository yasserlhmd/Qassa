#!/usr/bin/env bash
# Tells Cargo where FFmpeg for iOS is, for one kind of build, through
# ~/.cargo/config.toml. Xcode runs Cargo (`tauri ios xcode-script`) with a
# short list of environment variables, so FFMPEG_DIR and friends set in the
# shell never reach the build scripts; Cargo's own config file always does.
#
#   scripts/ios-cargo-env.sh <sim|device> <ffmpeg-dir> [debug|release]
#
# <ffmpeg-dir> holds what scripts/ios-ffmpeg.sh built for that kind
# (iphonesimulator or iphoneos). Writes over ~/.cargo/config.toml: meant
# for CI machines and build Macs, not a Mac with its own Cargo settings.
set -euo pipefail

KIND=${1:?sim or device}
FFMPEG=$(cd "${2:?ffmpeg dir}" && pwd)
PROFILE=${3:-debug}
case "$KIND" in
  sim) SDK=iphonesimulator; TRIPLE=aarch64_apple_ios_sim ;;
  device) SDK=iphoneos; TRIPLE=aarch64_apple_ios ;;
  *) echo "unknown kind $KIND" >&2; exit 1 ;;
esac
SYSROOT=$(xcrun --sdk "$SDK" --show-sdk-path)

mkdir -p "${CARGO_HOME:-$HOME/.cargo}"
{
  echo "[env]"
  echo "FFMPEG_DIR = \"$FFMPEG\""
  # bindgen (ffmpeg-sys-next, whisper-rs-sys) reads the iOS headers here.
  echo "BINDGEN_EXTRA_CLANG_ARGS_$TRIPLE = \"-isysroot $SYSROOT\""
  # The same as bundle > iOS > minimumSystemVersion in tauri.ios.conf.json.
  echo "IPHONEOS_DEPLOYMENT_TARGET = \"14.0\""
  echo
  echo "[build]"
  echo "incremental = false"
  echo
  if [ "$PROFILE" = debug ]; then
    # Optimised (a debug build of the engine is too slow to edit video),
    # with its checks, as on Android.
    echo "[profile.dev]"
    echo "opt-level = 2"
    echo "debug = 0"
  else
    # Thin LTO: the full LTO of the desktop builds needs more memory than a
    # CI Mac has.
    echo "[profile.release]"
    echo "lto = \"thin\""
    echo "codegen-units = 8"
  fi
} > "${CARGO_HOME:-$HOME/.cargo}/config.toml"
cat "${CARGO_HOME:-$HOME/.cargo}/config.toml"
