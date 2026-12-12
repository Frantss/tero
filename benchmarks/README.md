# Benchmarks

Each program in `programs/` is a pair: `x.tero` and a hand-written `x.js` that does the same work and prints the same result.

```
bun benchmarks/run.js [--engine bun|node|both] [--only a,b] [--rounds n] [--warmup n]
                      [--json out.json] [--compare base.json] [--tero-bin path] [--no-build]
```

- Builds `target/release/tero` (skip with `--no-build`), compiles every `.tero` to JS, then measures each pair on Bun (JavaScriptCore) and Node (V8).
- Both versions load the same way: the source text becomes a strict-mode function with captured `console` and `process`, and runs once per round in one process. The time includes the Tero runtime start-up.
- Variants run interleaved and rotated each round. After the warm-up rounds, the table shows the median.
- Columns: Tero ms, JS ms, ratio (Tero ÷ JS), output bytes of both, and whether the printed results are identical.
- `--json` writes the results. `benchmarks/baseline.json` is the reference for the current compiler.
- `--compare base.json` exits with 1 when a ratio is more than 10% worse than in the base file. A suspected regression is measured again (twice, with double the rounds) before it counts. Exit code 1 also means an error or a different result.
- `--tero-bin other/tero` also compiles with that binary and adds columns `alt ms`, `alt ratio` and `alt/tero`. Both compilers run interleaved, so use this to A/B a spike when the machine is busy.

## What the JS side may and may not do

- Same behaviour: plain objects are thrown for `Fail`, results have the same shape, and values that Tero treats as immutable are not mutated (array append copies).
- Int is a plain number, with no promotion to BigInt. The ratio on Int-heavy programs therefore includes the cost of unlimited Int.
- `map_set` uses the native `Map` and `Set`, because JS has no persistent collection. Tero uses persistent ones.
- `decimal_sum` uses integer cents, the usual hand-written way to add money.
- A new pair needs a `.tero` and a `.js` with the same name.
