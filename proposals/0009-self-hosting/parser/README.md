# 0009.3 · Parse Tero in Tero

[Self-hosting proposal](../README.md) · [Lexer](../lexer/README.md) · [Grammar](../../../spec/reference/A-grammar.md) · [Tests](test.mjs)

The parser reads all 11 of its own Tero files. On 15 December 2026, 135 parser tests passed with the compiler at `26b3f88`. The Rust compiler still builds the program. Parsing its own source is a frontend milestone, not a compiler bootstrap.

## Run it

Use the [lexer prerequisites](../lexer/README.md): Node with TypeScript stripping, the compiler and runtime Wasm builds, and Cargo for the differential tests. Set `COMPILER` to the absolute `compiler/` directory if it is outside the sibling `tero-compiler` worktree.

```sh
cd proposals/0009-self-hosting/parser
printf 'let x = a + b * c;' | node run.mjs
node run.mjs patterns.tero
node run.mjs ../../0007-cli-builder/spike/project/project.tero build
node --test --test-reporter=spec test.mjs
```

The first example prints a preorder traversal. Each row gives a node kind and its half-open UTF-8 byte range. The second binary expression covers `b * c`, so the tree groups the multiplication before the addition.

```text
Constant 0 18
Binary 8 17
Name 8 9
Binary 12 17
Name 12 13
Name 16 17
```

Input comes from the named file or standard input. The optional second argument selects the lexer's `source`, `build` or `test` mode. Diagnostics appear as rows, so a completed run can exit successfully with syntax errors. For `let x = a |> f(g(%)) |> h(%);` the result is `rule expressions.pipe.placeholder_depth 13 20`, pointing at the whole offending step.

## How the parser works

[The entry point](main.tero) runs the Tero lexer and preserves each token's spelling, spacing, lines and byte offsets. It stops on lexical issues. [The pure file parser](file.tero) returns an ordered array of parsed declarations and syntax failures. After a failure it searches for the next declaration and can retain a valid function between two invalid constants.

[Nodes](core.tero) use a closed sum of tags, a range of token indices and ordered children. Callers keep the original tokens for names, operators and literal spellings. The renderer exhaustively matches the tags and omits helper nodes that the Rust visitor does not expose.

- [Expressions](expr.tero) use precedence climbing. [Pipes](pipes.tero) check step shape, length and placeholder placement.
- [Patterns](patterns.tero) cover nested destructuring, ranges, alternatives, guards and multiple scrutinees. Lookahead distinguishes the arms in `match kind == Kind.Eof { ... }` from variant fields.
- [Types](types.tero) and [declarations](file.tero) consume imports, signatures, type arguments, records, sums and brands. [Blocks](blocks.tero) include statements and lambda bodies.
- [Effects](effects.tero) cover operations, handlers, installation, cleanup and marked calls. [Machines](machines.tero) parse state bodies, work, timers and transition outcomes. [Test files](testing.tero) add suites, cases and generated arguments.

## What passed

| Inputs | Cases |
|---|---:|
| Parser and lexer sources | 17 |
| CLI and configuration spikes | 19 |
| Compiler programs | 54 |
| Compiler conformance fixture | 1 |
| Focused grammar and recovery tests | 44 |

The [Rust adapter](oracle.rs) runs `tero_lexer` and `tero_parser` on the same input and traverses `tero_ast` without node IDs. Valid examples compare ordered node categories and spans for imports, declarations, selected statements, expressions and patterns. Negative examples compare diagnostic classes, rule IDs and spans. A separate recovery test asserts the exact surviving subtree between errors.

These comparisons do not establish complete AST equivalence. The visitor skips details such as type arguments, field names, binders and decoded literals. A matching traversal can hide differences in parentage. Some productions accept more than the grammar allows. Recovery discards the failed declaration, and a soft error in Rust can stop a declaration here. The spike has no equivalent of Rust's nesting limit. Use small fixtures. The driver recompiles per input, so test timings include compilation and output.

## Compiler findings

Two early versions failed Core validation with `read of … after last_use` and no rule ID. One matched on a separator after a parsed child and reused the child. The other selected the handler start index in a match with a failing arm and reused the token array. Moving those matches to `separator` and `handler_start` let both programs compile. These observations need reduced reproductions before attributing a cause.

The next comparison can retain child counts and type structure, then check recovery inside a declaration. The [traversal experiment](../README.md) still needs to measure allocation and execution separately from the host.
