# 0009 · Self-hosting Tero

**Status: Draft** · 15 December 2026

[Proposal index](../README.md) · [Reference](../../spec/README.md)

## Decision requested

Build a compiler in ordinary Tero that can compile its own source to WebAssembly. Use the Rust compiler as the first seed and compare the two implementations one pass at a time. Keep the Rust runtime and the independent conformance runner. A native backend can follow separately.

The compiler gives us a workload that [Tracker](../0006-web-servers/README.md) does not cover. A lexer scans a whole file, a checker revisits a graph of types, and an emitter builds a binary. Each can expose excessive copying even when a small application runs well. Measure these costs before adding language features.

## First comparison

[Run the lexer spike](lexer/README.md) to compare the Tero scanner with the Rust lexer.

Give both lexers the exact UTF-8 bytes of this source fragment:

```text
let size = 1_024i;
```

Expect `let` at bytes `[0,3)`, `size` at `[4,8)`, `=` at `[9,10)`, the integer at `[11,17)` and `;` at `[17,18)`. End of input is at byte 18 without a trailing newline. Removing the underscore gives a diagnostic for `[lexical.number.grouping]`. Putting `// π` and a line feed before the fragment shifts every byte offset by six, even though the prefix has five code points.

Compare the ordered token kinds, original spellings, half-open byte spans, preceding whitespace and diagnostic rule IDs and sites. Compare decoded values separately as each literal family lands. Preserve the first disagreement as a small regression case. Resolve it against [chapter 3](../../spec/reference/03-lexical-structure.md), including `[lexical.source.encoding]`, `[lexical.comment.line]`, `[lexical.name.forms]` and `[lexical.number.suffix]`. Keep undecided cases such as `[lexical.space.tab]` separate from failures. A matching Rust result cannot settle an Open rule.

## Compiler boundary

A host supplies an explicit project snapshot: logical paths, file contents, build mode, roots, library revision and target. The compiler returns diagnostics and, on success, an artifact. The [CLI](../0007-cli-builder/README.md) and browser adapters handle I/O. The compiler does not search the working directory or read ambient configuration.

Use typed IDs to refer to entries in tables for symbols, types and control-flow blocks. This represents cycles without storing cyclic values. Test traversal and construction under the existing ownership model. Keep the compiler on the same library and capability rules as application code.

The current Wasm experiments cannot install native file or argument handlers under `[host.wasm]`. A fixture can supply input for an isolated pass. Before bootstrapping, pass arbitrary source bytes at runtime and return binary artifacts without generating new Tero source for each input. Verify UTF-8 handling, binary buffers, integer encodings and the runtime ABI before choosing any new public APIs.

## Delivery checks

The [lexer](lexer/README.md) and [parser](parser/README.md) spikes can read their own source. The parser comparison ran before the traversal measurements. Performance remains an open question.

| Experiment | Evidence needed to move on |
|---|---|
| 0009.1 Lexer | Compare valid and malformed inputs, including the lexer's own source and the 0007 and 0008 programs. List unsupported cases explicitly. |
| 0009.2 Cost of traversal | Vary file size, token density and nesting. Separate compilation from execution. Record elapsed time, peak memory and, where observable, allocations and bytes copied. |
| 0009.3 Parser | Compare syntax trees and recovery diagnostics after removing implementation-specific node IDs. |
| 0009.4 Host | Compile two different snapshots with one compiler instance. Rebuild the first snapshot and check that no state carried over. |
| 0009.5 Checker | Compare bindings, inferred types, coverage, capabilities, failures and ownership decisions. Run valid and invalid projects through both checkers. |
| 0009.6 Core IR | Validate a versioned interchange with the Rust backend. Compare behavior after lowering, including cleanup and suspension. This completes the frontend. |
| 0009.7 Wasm | Emit and validate modules in Tero. Run them against the pinned runtime and compare output, exit status and defects. |
| 0009.8 Bootstrap | Rebuild the compiler twice with the Tero implementation. Compare artifacts and run conformance independently. |

Keep the Rust path available at every step. A spike can report a gap without replacing a working pass. Record compiler revision, corpus and supported rules alongside each result. Propose any change to language behavior in the Reference first.

## Rebuilding the compiler

Pin one source snapshot `S`, library, target, ABI and build options. Sort logical inputs and keep timestamps, absolute checkout paths and nondeterministic table iteration out of artifacts.

```text
C1 = Rust compiler(S)
C2 = C1(S)
C3 = C2(S)
```

C1 must compile S without invoking a Rust compiler pass. C2 and C3 must match byte for byte. C1 may differ because the seed uses a different code generator. A stable result can still contain a bug, so run the conformance suite and differential programs as separate release checks.

For subsequent releases, publish a seed with its digest, source revision, runtime and rebuild instructions. Implement a new feature using syntax the previous seed understands before using that feature in compiler sources. If a release breaks that sequence, preserve an intermediate seed and test both steps. Retain the last reproducible Rust bootstrap path for recovery.

## History

- **15 December 2026 · Draft opened.** Start with a lexer comparison to test source traversal and diagnostics before committing to a frontend rewrite.
- **15 December 2026 · [Parser spike](parser/README.md).** Compare syntax trees and diagnostic sites on the existing Wasm host. Keep the proposal in Draft while tree coverage and performance remain incomplete.
