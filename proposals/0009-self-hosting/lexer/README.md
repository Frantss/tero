# 0009.1 · Compare a Tero lexer with Rust

[Self-hosting proposal](../README.md) · [Scanner](scan.tero) · [Comparison suite](test.mjs)

The scanner can read its own six Tero files. On 15 December 2026, all 130 comparisons passed against `tero_lexer` at `26b3f88`. This establishes agreement on token boundaries and diagnostic sites for this corpus. A parser would still need decoded literal values.

## Run it

Use Node with TypeScript stripping (tested on 26.13.1). The [0007 runner](../../0007-cli-builder/spike/run.mjs) expects a sibling `tero-compiler/compiler` checkout containing `web/dist/tero_compiler.wasm` and `web/dist/tero_rt.wasm`. Set `COMPILER` to an absolute `compiler/` directory to override it. Tests also need Cargo and the compiler dependencies available offline.

```sh
cd proposals/0009-self-hosting/lexer
printf 'let size = 1_024i;' | node run.mjs
node run.mjs scan.tero
node run.mjs ../../0007-cli-builder/spike/project/project.tero build
node --test --test-reporter=spec test.mjs
```

The first command with `printf` produces:

```text
Keyword 0 3 false 0 0
SnakeName 4 8 true 0 0
Punct 9 10 true 0 0
Int 11 17 true 0 0
Punct 17 18 false 0 0
Eof 18 18 false 0 0
```

The internal token also retains its spelling for the parser, with fixture markers for `}` and carriage return. Each printed token gives its category, start byte, exclusive end byte, preceding whitespace flag and zero-based first and last lines. Read the spelling from that byte range in the original UTF-8 input. The optional mode is `source` (default), `build` or `test`. It controls which words are reserved.

Diagnostics are data. For `1024i`, the scanner prints `rule lexical.number.grouping 0 4` and resumes after the suffix. `undecided` identifies an Open rule, for example `[lexical.space.tab]`. The runner exits successfully when it completes the scan, including scans that report errors.

## What the tests compare

| Input | Cases |
|---|---:|
| All marked examples in [chapter 3](../../../spec/reference/03-lexical-structure.md) | 29 |
| Lexer source | 6 |
| [CLI](../../0007-cli-builder/spike/README.md) and [configuration](../../0008-configuration-manager/spike/README.md) sources | 20 |
| Compiler programs | 54 |
| Compiler conformance fixture | 1 |
| Focused cases, including mode switches and UTF-8 spans | 20 |

The suite builds a [Rust adapter](oracle.rs) in a temporary directory. Both implementations receive the same source and mode. The adapter exposes the token and diagnostic streams separately, so the tests preserve order within each stream. They compare categories and spans, including EOF, plus whitespace, line numbers, diagnostic classes and rule IDs. Chapter examples also check the Reference expectation directly. Missing semicolons, comma placement and interpolation printability belong to later passes.

## Findings

- [The scanner](scan.tero) walks `String.code_points` by index and tracks UTF-8 bytes independently. It can report the exact byte after a Unicode comment. It materializes an array of strings for the entire file. Measure allocation and scaling before choosing this representation for a compiler.
- [Names and numbers](words.tero) use ordinary functions and pattern matching. Integer magnitude is checked as digit text so the magnitude of the minimum signed integer fits. Unicode name detection only recognizes letters with case mappings. `[lexical.name.letters]` remains Open.
- [Strings](strings.tero) check escapes and interpolation paths. [Time literals](time.tero) check the spelling before calling the standard library's temporal parsers. The spike follows Draft rules for malformed escapes and restricted time forms. Edge cases in multiline indentation, exotic numeric forms, calendar ranges and recovery after multiple errors need more coverage.
- [The host](run.mjs) recompiles a virtual project for each input. It chooses two unused private-use characters to carry `}` and carriage return through the string literal bridge. Tero counts both markers as one original byte. This avoids settling `[lexical.string.close_brace]` or `[lexical.source.line_end]`. The runner requires valid UTF-8 and cannot transport arbitrary control characters. The scanner has no native filesystem dependency.

The next comparison needs token payloads: precise keyword and punctuation variants, numeric values, decoded string parts and temporal values. Separate input transport and compilation from timed execution before comparing performance with Rust.
