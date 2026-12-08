#!/usr/bin/env bash
# Builds Qassa in the browser: the Rust engine for WebAssembly
# (crates/qassa-web), its JavaScript glue, then the web app
# (apps/desktop/dist-web). Needs: rustup target wasm32-unknown-unknown,
# wasm-bindgen-cli at the version in Cargo.lock, pnpm. See docs/web.md.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build -p qassa-web --target wasm32-unknown-unknown --profile web
want=$(awk '/^name = "wasm-bindgen"$/{getline; gsub(/version = |"/,""); print; exit}' Cargo.lock)
have=$(wasm-bindgen --version 2>/dev/null | awk '{print $2}')
if [ "$want" != "$have" ]; then
  echo "wasm-bindgen-cli $want is needed (found ${have:-none}): cargo install wasm-bindgen-cli --version $want --locked" >&2
  exit 1
fi
wasm-bindgen --target web --out-dir apps/desktop/src/web/pkg target/wasm32-unknown-unknown/web/qassa_web.wasm
# wasm-opt (binaryen) can make the download smaller, but older versions
# break the reference-types tables that newer Rust emits ("Table.set():
# Argument 1 is invalid"), so it runs only when asked: QASSA_WASM_OPT=1.
if [ "${QASSA_WASM_OPT:-0}" = 1 ] && command -v wasm-opt >/dev/null; then
  wasm-opt -Oz --all-features \
    apps/desktop/src/web/pkg/qassa_web_bg.wasm -o apps/desktop/src/web/pkg/qassa_web_bg.wasm
fi
cd apps/desktop
pnpm build:web
