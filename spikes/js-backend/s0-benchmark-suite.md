# S0: Benchmark suite

Branch `spike/js-perf`, commits `c2c0e71` and `3b6c1b2`. The suite is `benchmarks/` on that branch.

Command: `bun benchmarks/run.js [--engine bun|node|both] [--only a,b] [--rounds n] [--warmup n] [--json out.json] [--compare base.json] [--tero-bin other/tero] [--no-build]. Run from /Users/frantssbongiovanni/development/tero-perf (full run takes about 100 s).`

## Baseline (before any spike)

Ratio = Tero time / JS time, median of 10 rounds after 3 warm-up rounds. Compiler at b82f66b, Bun 1.4.0 (JavaScriptCore) and Node v26.13.1 (V8). Every pair printed the same result. The machine was under load from other work (load average 4–10).

Bun (JavaScriptCore):
| benchmark | tero ms | js ms | ratio | tero bytes | js bytes | same |
|:--|--:|--:|--:|--:|--:|--:|
| array_append | 462.0 | 467.8 | 0.99x | 61141 | 489 | yes |
| array_pipeline | 48.9 | 7.57 | 6.46x | 60299 | 369 | yes |
| decimal_sum | 290.4 | 0.61 | 477.40x | 60510 | 515 | yes |
| effects | 174.7 | 4.83 | 36.20x | 60464 | 380 | yes |
| fail_0 | 137.1 | 2.40 | 57.23x | 62816 | 890 | yes |
| fail_1 | 155.7 | 5.70 | 27.30x | 62814 | 888 | yes |
| fail_50 | 564.9 | 30.7 | 18.37x | 62813 | 887 | yes |
| fib | 40.8 | 12.0 | 3.40x | 59912 | 194 | yes |
| generator_pipeline | 161.1 | 3.79 | 42.53x | 63003 | 463 | yes |
| interpreter | 34.0 | 32.5 | 1.05x | 67415 | 2253 | yes |
| loop | 7.60 | 6.19 | 1.23x | 60045 | 241 | yes |
| machine_events | 235.6 | 7.64 | 30.82x | 63705 | 1032 | yes |
| map_set | 132.6 | 4.92 | 26.93x | 61009 | 580 | yes |
| task_fanout | 8.50 | 0.99 | 8.63x | 60585 | 536 | yes |
| tree | 33.6 | 25.0 | 1.34x | 60737 | 483 | yes |
| with_entry | 305.8 | 10.0 | 30.44x | 60769 | 462 | yes |

Node (V8):
| benchmark | tero ms | js ms | ratio | tero bytes | js bytes | same |
|:--|--:|--:|--:|--:|--:|--:|
| array_append | 219.1 | 217.9 | 1.01x | 61141 | 489 | yes |
| array_pipeline | 42.8 | 20.1 | 2.13x | 60299 | 369 | yes |
| decimal_sum | 184.3 | 5.98 | 30.82x | 60510 | 515 | yes |
| effects | 198.3 | 6.26 | 31.70x | 60464 | 380 | yes |
| fail_0 | 259.7 | 4.33 | 59.99x | 62816 | 890 | yes |
| fail_1 | 272.5 | 4.61 | 59.10x | 62814 | 888 | yes |
| fail_50 | 530.5 | 15.5 | 34.25x | 62813 | 887 | yes |
| fib | 20.2 | 16.1 | 1.25x | 59912 | 194 | yes |
| generator_pipeline | 262.8 | 8.06 | 32.60x | 63003 | 463 | yes |
| interpreter | 29.8 | 26.6 | 1.12x | 60045 | 2253 | yes |
| loop | 41.5 | 53.0 | 0.78x | 60045 | 241 | yes |
| machine_events | 293.9 | 7.59 | 38.70x | 63705 | 1032 | yes |
| map_set | 107.1 | 10.3 | 10.38x | 61009 | 580 | yes |
| task_fanout | 43.6 | 1.91 | 22.85x | 60585 | 536 | yes |
| tree | 39.3 | 41.0 | 0.96x | 60737 | 483 | yes |
| with_entry | 616.1 | 7.91 | 77.85x | 60769 | 462 | yes |

(Node interpreter row: tero bytes is 67415, as on Bun. I mistyped it as 60045 in this table, and baseline.json has the correct figure.)

## Notes

What I did: I reused the earlier run.js, measure.js and the 16 program pairs after checking each one. I changed two things. array_append.js now copies on every append (`items = [...items, index]`), because Tero values are immutable. The old version used push, which gave ratios of 590x on Bun and 111x on Node. I also added a confirmation step to --compare: a suspected regression of more than 10% is measured again twice with double the rounds before it counts.

Tested: --tero-bin interleaves a second compiler and adds alt ms, alt ratio and alt/tero columns. I tested it by passing a copy of the same binary, which gave alt/tero between 0.99x and 1.02x. --compare exits 1 on a forged base file that was 2x better, and exits 0 against a real earlier run. Two back-to-back identical runs differed by up to 20% on single rows under load. That is why the re-measure step exists, and why --tero-bin is the better way to A/B a spike on a busy machine.

Comparability caveats (also in benchmarks/README.md):
- JS Int is a plain double with no BigInt promotion, so the Int-heavy ratios (fib, loop, tree) include the cost of Tero's unlimited Int. That is the S6 question.
- map_set uses native mutable Map and Set on the JS side, because JS has no persistent map.
- decimal_sum uses integer cents on the JS side, the usual hand-written way to add money, while Tero uses a BigInt-coefficient Decimal. This explains the 477x on Bun and 31x on Node.
- The timing includes the roughly 60 KB Tero runtime start-up on every round. The effect is largest on small programs such as task_fanout, loop and fib.
- loop on Node: the hand-written JS (53 ms) is slower than the Tero output (41 ms), probably because V8 handles the double-valued accumulator badly in the JS version. Treat the 0.78x as a V8 quirk, not a win.

Files: benchmarks/{run.js, measure.js, README.md, baseline.json, programs/*.tero|*.js}. benchmarks/.build is git-ignored. I made two commits: c2c0e71 for the suite and 3b6c1b2 for the baseline. baseline.json records the compiler at b82f66b. I ran the whole suite on the release build: all 16 pairs on both engines gave identical output.

The synthesis found a load-order bias on Bun in this suite (the second program loaded runs up to 30% faster). Fix it before using the suite as a gate. See [synthesis.md](synthesis.md).
