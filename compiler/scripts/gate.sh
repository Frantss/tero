#!/bin/sh
set -eu
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
compiler=$(cd "$(dirname "$0")/.." && pwd)
cd "$compiler"
floors="$compiler/conformance/floors.txt"
floor_of() {
  awk -v level="$1" '$1 == level { print $2 }' "$floors"
}
floor="${TERO_CONFORMANCE_FLOOR:-$(floor_of pass)}"

step() {
  printf '\n== %s\n' "$1"
}

step "Rust: format, build, lint, test"
cargo fmt --check
cargo build
cargo clippy --all-targets -- -D warnings
cargo test

step "Test categories: every target and case has one, the runner works"
bun scripts/check.ts --lint --cases
bun test scripts

step "Rust: wasm32 build of the shipped crates"
cargo build --target wasm32-unknown-unknown -p tero_driver -p tero_wasm -p tero_rt -p tero_web

step "Web: install, build the wasm, type check, test"
cargo run -q -p tero_wasm --example clock_fixture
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
report=$(cargo run -q -p tero_conformance)
totals=$(printf '%s\n' "$report" | grep '^| total')
rooted=$(printf '%s\n' "$report" | grep '^| rooted total' | head -1)
printf '%s\n%s\n' "$totals" "$rooted"
column() {
  printf '%s\n' "$1" | awk -F'|' -v n="$2" '{ gsub(/ /, "", $n); print $n }'
}
need() {
  if [ "$2" -lt "$3" ]; then
    printf 'conformance %s %s examples, fewer than the floor %s\n' "$1" "$2" "$3"
    exit 1
  fi
}
need passes "$(column "$totals" 6)" "$floor"
need checks "$(column "$rooted" 5)" "$(floor_of checks)"
need lowers "$(column "$rooted" 6)" "$(floor_of lowers)"
need validates "$(column "$rooted" 7)" "$(floor_of validates)"
cargo run -q -p tero_conformance --example emission | head -3

step "Gate passed"