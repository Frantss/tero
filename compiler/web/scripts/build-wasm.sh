#!/bin/sh
set -eu
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
here=$(cd "$(dirname "$0")/.." && pwd)
workspace="$here/.."
cargo build --manifest-path "$workspace/Cargo.toml" --profile web --target wasm32-unknown-unknown -p tero_web -p tero_rt
mkdir -p "$here/dist"
cp "$workspace/target/wasm32-unknown-unknown/web/tero_web.wasm" "$here/dist/tero_compiler.wasm"
cp "$workspace/target/wasm32-unknown-unknown/web/tero_rt.wasm" "$here/dist/tero_rt.wasm"
