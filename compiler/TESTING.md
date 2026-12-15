# Testing

Three tiers, one command each. Run commands from `compiler/`.

| Tier | Command | Runs | Use it |
|---|---|---|---|
| fast | `scripts/check.sh <category>...`, `--changed [base]`, `--tag`, `--sample <fraction>` | the categories and kinds you name, or your diff touches | while you iterate |
| full | `scripts/check.sh --full` (= `scripts/gate.sh`) | everything except the slow tier: every Rust test, the web and browser tests, the conformance floors | before every merge |
| release | `scripts/check.sh --release` | the full tier, the slow tier, `scripts/bench.sh` | milestone gates and before merging big work |

## Categories and kinds

`tests/categories.toml` is the one manifest. Every test target, every case of every Rust test binary, every sample
program, every harvested program, every web test file and every Reference chapter has

- one or more **leaf categories** (the feature it covers), and
- one or more **kind tags** (what it checks): `correctness`, `regression`, `performance`, `conformance`,
  `diagnostics`, `soundness`, `robustness`, `integration`, `benchmark`.

Category names are dotted: `check.sh time` runs `time.*`, `check.sh time.fields` one leaf. Kind tags go in
`[[kind]]` entries at the level of a binary, or of the cases whose names match a regular expression where a file
mixes kinds. `check.sh --list` prints every leaf and every tag with its count.

`check.sh --lint --cases` fails when a target, case or source path has no category, a case has no kind tag, an
ignored case is neither slow nor blocked, or an entry matches nothing. The gate runs it, so a new test file needs
one line in `[[unit]]` and one in `[[kind]]` (a glob such as `tero_wasm/frame_*` covers a family).

## Fast tier

- `check.sh <category>...` builds only the crates of those categories and runs their cases.
- `check.sh --changed [base]` maps the paths changed since `base` (default `feat/compiler`, uncommitted work
  included) to categories through `[[path]]`, then runs `cargo fmt --check`, clippy on the touched crates, the smoke
  set and those categories.
- `--tag a,b` keeps the tests with any of those kinds, `--exclude-tag c` drops tests with a kind. They combine with
  categories, `--changed` and `--sample`: `check.sh time --tag regression`,
  `check.sh --changed --tag correctness,diagnostics`, `check.sh --exclude-tag soundness --sample 0.05`.
  `--tag benchmark` runs `scripts/bench.sh` for the selected categories. The smoke set ignores tags.
- `check.sh --sample <fraction> [--seed S] <selection>` runs a random fraction of the selection, from above 0 to 1
  (`--sample 0.2`; `--sample 1` is every test, in the order the seed gives): single cases, single
  generated seeds (`TERO_SEEDS`), single sample and harvested programs (`TERO_PROGRAMS`, `TERO_HARVEST`). Every
  leaf in the selection gets at least one test. The run prints its seed; `--seed` repeats it. A failure prints the
  `cargo test` command that reruns only the failed tests. Format, clippy and the smoke set are never sampled.
- `check.sh --timings [category]...` runs each leaf alone and prints its wall time; `--timings --by-tag` does the
  same for each kind.
- `TERO_PROFILE=release` runs the same commands on release builds. The browser test needs `TERO_BROWSER`.

## Slow tier

A test that needs more than about twenty seconds in release, or a lot of memory, is `#[ignore = "slow"]` and listed
under `[[slow]]` in the manifest, so `cargo test` and the gate skip it. `check.sh --release`,
`check.sh --slow-only` and `check.sh --slow <category>` run those cases by name, always on release builds. Harvested
programs that need a long time or a lot of memory go in `harvest/<category>/slow/`. Cases ignored until the
language owner decides a rule are listed under `[[blocked]]`; no tier runs them.

## Benchmarks

`scripts/bench.sh [category...]` measures the scaling workloads (`tero_wasm/examples/scaling.rs`), compile times and
module sizes on release builds at two or three sizes, one at a time, and appends one line per workload to
`bench/history.tsv`: commit, date, workload, size, median ms, peak pages. It refuses to run on uncommitted code.
The benchmarks are not part of the gate.

## Harvested programs

`harvest/<category>/<name>.tero` is the `app/main.tero` of the `hello` project, with `<name>.stdout` and, unless the
program exits with 0, `<name>.end` (`exit N`, or `defect RULE PLACE`). A program that needs other files is a folder
with `expected.stdout` and `expected.end`. `tero_web/tests/harvest.rs` compiles them, runs them in one host
process and compares. Each expected output was checked against the Reference; the harvested programs are tagged
`regression` and `correctness`. A program that pins an Open rule, a point the Reference leaves unspecified (such as the
order of calls to a compare function), or a host-dependent stack depth is not harvested. Programs written for the
`probes` feature have their `probe_` stubs renamed `stub_`, so their output does not depend on it. A leaf with
more than about forty programs is split into topics (`collections-strings.arrays.*`); the tests that were already
there sit in `<leaf>.core`.
