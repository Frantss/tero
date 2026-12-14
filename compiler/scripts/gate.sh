#!/bin/sh
set -eu
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
floor="${TERO_CONFORMANCE_FLOOR:-319}"
compiler=$(cd "$(dirname "$0")/.." && pwd)
cd "$compiler"

step() {
  printf '\n== %s\n' "$1"
}

step "Rust: format, build, lint, test"
cargo fmt --check
cargo build
cargo clippy --all-targets -- -D warnings
cargo test

step "Rust: wasm32 build of the shipped crates"
cargo build --target wasm32-unknown-unknown -p tero_driver -p tero_wasm -p tero_rt -p tero_web

step "Web: install, build the wasm, type check, test"
cd "$compiler/web"
bun install --frozen-lockfile
rm -rf example/node_modules
bun install --cwd example --frozen-lockfile
sh scripts/build-wasm.sh
bun run check
bun run test
bun run build:example
browser=$(bun run test:browser 2>&1) || { printf '%s\n' "$browser"; exit 1; }
printf '%s\n' "$browser"
case "$browser" in
  *"Browser tests skipped"*) printf 'the browser test was skipped: set TERO_BROWSER to an installed Chromium\n'; exit 1 ;;
esac
for file in dist/tero_compiler.wasm dist/tero_rt.wasm; do
  printf '%s: %s bytes, %s gzipped\n' "$file" "$(wc -c < "$file" | tr -d ' ')" "$(gzip -9c "$file" | wc -c | tr -d ' ')"
done

step "Conformance"
cd "$compiler"
totals=$(cargo run -q -p tero_conformance | grep '^| total')
printf '%s\n' "$totals"
pass=$(printf '%s\n' "$totals" | awk -F'|' '{ gsub(/ /, "", $6); print $6 }')
if [ "$pass" -lt "$floor" ]; then
  printf 'conformance passes %s examples, fewer than the floor %s\n' "$pass" "$floor"
  exit 1
fi
cargo run -q -p tero_conformance --example emission | head -3

step "Gate passed"