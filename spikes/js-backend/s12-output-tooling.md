# S12: Output tooling: tree-shake, minify, source maps

Prototype: branch `spike/s12-output-tooling`, commit `c0acbd2`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

No, the emitter does not need a JS syntax tree for size. The text emitter plus an oxc post-pass (parse, runtime tree-shake, minify) cuts hello world from 59.3 KB to 7.1 KB shaken and 3.0 KB minified, and invoice_sync from 70.0 KB to 31.6 KB shaken and 12.8 KB minified. The pass costs 1-2 ms and output is identical on Bun and Node for all 40 examples. Source maps are the one real argument for a tree, and they need spans in the Core IR, which has none today.

## Measurements (taken with two spikes running at a time)

Bytes raw / shaken / minified (gzip of minified): hello 59,323 / 7,081 / 2,978 (1,280). invoice_sync 70,029 / 31,624 / 12,848 (4,664). 40 examples summed: 2.50 MB / 0.59 MB / 0.24 MB. Benchmark programs: 3.6-10.7 KB minified vs 60-67 KB raw. bun build --minify alone, no shaking: 28.0 KB for hello. In-process pass, median of 20: shake 0.9-1.3 ms, minify 0.2-1.3 ms. tero build wall time with the tool as a second process, median of 60 interleaved: hello 3.2 to 6.9 ms, invoice 4.6 to 9.3 ms. Cold start raw to minified, median of 60 interleaved, IQR 1-7%: hello node 29.2 to 28.1 ms, hello bun 7.4 to 6.6 ms, invoice node 31.9 to 30.9 ms, invoice bun 14.4 to 13.7 ms. Steady state, 16 benchmarks, 30 rounds, 5 warm-up, interleaved against baseline, minified output: alt/tero 0.99-1.02x on 15 of 16 Node programs (map_set 0.94x), 1.00-1.09x on most Bun ones. Bun outliers effects 1.14x and task_fanout 0.70x have IQR 20-48%, so they are noise. Tero/JS ratios are unchanged.

## Adoption plan

Add a post-pass to the JS emitter in Rust, behind a release flag, and keep the text emitter. The pass parses the emitted file with oxc_parser and oxc_semantic, removes unreachable runtime declarations and Object.assign properties by reachability, then minifies with oxc_minifier and oxc_codegen. Effort is 2-3 days to move the prototype from benchmarks/output-tooling into src/js with tests. Risks: it relies on runtime conventions such as Object.assign(runtime, ...), and a bare use of runtime keeps everything. Fix with a unit test that checks no bare use appears. Source maps need a span on each Core IR function and statement first, then a statement-level map from the text emitter. Do that when error locations are wanted. An alternative to the oxc pass is a compile-time dependency table for the runtime, which avoids the oxc dependency in the compiler. Native does not need any of this.

## Language implications

- None for the language. Runtime errors can only point at .tero lines once the Core IR carries spans.

## Caveats

- Measurement-only prototype: a separate crate at benchmarks/output-tooling, the compiler is unchanged and cargo test was not run.
- Only the oxc 0.159 crates were measured; no source map back to .tero was built.
- Tree-shaking keeps a runtime part whenever the program touches it, including equals and hash pulling in the Map code via runtime.PersistentMap checks.
- Steady-state alt/tero shows no gain or loss; Bun outliers are noise from a shared machine.
- Clean build cost of the oxc dependencies was not measured because kache caches builds; 111 crates, 3.8 MB tool binary.
