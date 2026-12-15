# 0010 · Live diagnostics and type hints in the Playground

**Status: Draft** · 15 December 2026

[Proposal index](../README.md) · [Reference](../../spec/README.md) · [Browser compiler](../../compiler/web/README.md)

## Decision requested

Let the Playground check the current program while the reader edits it. Show errors at their source and explain the types the compiler inferred. Keep **Run** as the only action that executes a program.

Deliver diagnostics first using the existing browser compiler. Then add a check-only `analyze(files)` operation to `@tero/web` and use it for diagnostics and type inspection. Keep the type checker in the compiler. The editor only needs source ranges and display text.

## What the reader sees

Start with [Hello, Tero](../../compiler/programs/hello/app/main.tero). These two lines come from its `main` function:

```tero
let count = 3i;
let name = "Tero";
```

Hover over `count`, tap it or invoke **Inspect** with the caret on it. A small popover reads **count · Int**. Inspecting `name` shows **name · String**. Inspecting a function shows its declared signature, including any `needs` and `fails` lines.

Change `3i` to `12345i`. After a short pause, the editor marks the compiler's range. The popover shows the compiler message and `[lexical.number.grouping]`. Opening the rule explains the grouping requirement and links to the [full rule](../../spec/reference/03-lexical-structure.md). Change the literal to `12_345i`. The error clears, and inspection again reports `Int`. The console still shows the last explicit run, marked as out of date.

A `let` binding has no type annotation in Tero. Never display `let count: Int = 3i;` as if it were valid source. Optional persistent hints belong after the statement, visually separate from the text. They never enter the draft, clipboard, selection, undo history or compiler input.

## Delivery

### 1. Live diagnostics with the current API

Start a check after **400 ms** without edits. This is an initial tuning value. Wait for composition to finish. Capture the selected example, the complete file map and a monotonically increasing revision. Use the same project files as Run, including the current `app/main.tero` draft.

Call `compile(files)` in the existing worker. Discard successful modules without calling `runModule`. This first stage pays for code generation on successful checks. Measure that cost before enabling automatic checks by default on mobile.

- Allow one background check in flight and one pending snapshot. Replace the pending snapshot on each edit. The current compiler queues jobs, so coalesce requests **before** calling it.
- Run cancels the debounce and takes the next slot ahead of pending checks. An active check may finish first. Measure the added wait. Reuse current Run diagnostics for the same revision rather than checking twice.
- On edit, reset or example change, invalidate the previous revision immediately. Close its popovers and clear its marks. Ignore late results, even after switching away and back to the same example.
- Keep live results in a **Problems** control next to the filename. Show the count and an accessible list with locations. Selecting a location focuses its range. Reuse the console's diagnostic formatting and rule previews. Background checks never replace output, change Run to Stop or flash a compiling indicator.
- Underline only ranges in the editable file. Use a caret marker for a zero-width location. Keep related labels, other files and missing locations in the list. Report worker failures as an unavailable check, not a source error. Allow retry and keep Run available.

### 2. Expose a check-only compiler operation

Today the [driver](../../compiler/crates/tero_driver/src/lib.rs) calls `tero_check::check` and can stop at `Stop::AfterCheck`. Its `Compilation` does not retain the [typed program](../../compiler/crates/tero_types/src/lib.rs). The [web adapter](../../compiler/crates/tero_web/src/lib.rs) currently lowers the program and returns either diagnostics or WebAssembly. Changing the stop point alone cannot provide hover types.

Add an analysis path that projects facts while the syntax tree, resolution tables and `TypedProgram` are all available. Reuse the existing project, library, build mode and root policy. Skip lowering, emission and execution. Leave the normal compile result and its allocation costs unchanged.

Proposed TypeScript surface, using the existing `Diagnostic` and `Position` types:

```ts
type Fact = {
  path: string
  start: Position
  end: Position
  kind: 'binding' | 'expression' | 'signature'
  display: string
}

type Analysis = {
  diagnostics: Diagnostic[]
  facts: Fact[]
}

interface Compiler {
  analyze(files: Record<string, string>): Promise<Analysis>
}
```

This adds one method alongside `compile` and `dispose`. Extend the Rust web interface, generated TypeScript declarations, worker protocol and browser client together. Keep application revision numbers outside the compiler. Return both arrays in one response so hovering does not start another check.

| Source target | Compiler evidence | Display |
|---|---|---|
| Bound name | Resolved local and `local_types` or `pattern_types` | Inferred type of that binding |
| Expression | Syntax node and `expr_types` | Type of the selected expression |
| Function name or resolved call | Definition, `signatures` and declaration names | Declared signature with effects and failures |

Resolve identifiers and format Tero types in Rust. Use the bound name's span, not the whole declaration. Do not expose internal IDs, synthetic nodes, library implementation details or recovery placeholders. Emit facts for user files in deterministic source order. A call's declared signature and its inferred result are distinct facts.

Use half-open UTF-8 byte ranges and the existing one-based line and code-point column convention. Map byte boundaries to UTF-16 offsets once per editor revision. Never use a byte offset as a JavaScript string index.

Initially return diagnostics and **no facts** when checking fails. If a later stage can prove individual facts independent of an error, return only those facts from the current revision. A previous successful check is never evidence about the current text. A clean analysis means the front end accepted the program, not that the backend can emit or execute it.

### 3. Inspect types without changing how editing works

Move background checks to `analyze`. Keep `compile` for Run. Show diagnostics before type facts at the same location. For overlapping facts, prefer a declaration or callable name on its identifier, then the smallest enclosing expression. Make the result type available alongside a callable signature when both apply.

The Playground uses a native textarea over a highlighted mirror. A textarea does not expose a DOM element per token. Use the caret offset for keyboard inspection and tapping. For pointer hover, map the pointer through the mirror's rendered text ranges, accounting for wrapping and both scroll axes. Do not intercept normal selection, scrolling or composition. If pointer mapping is unreliable, offer caret inspection alone.

Use the existing rule popover pattern. Escape dismisses the preview and returns focus to the editor. The Problems list and Inspect action must work without a mouse. Localize controls in English, Uruguayan Spanish and Brazilian Portuguese. Preserve compiler messages and normative rule text.

Ship hover and caret inspection first. Offer persistent hints only if they fit in unused line space without moving text or obscuring the caret. Hide them on crowded lines. Keep autocomplete, automatic fixes, language changes and a language server outside this proposal.

## Verification and release criteria

| Check | Required result |
|---|---|
| Edit `3i` to `12345i`, then `12_345i` | Show `[lexical.number.grouping]` at the compiler span, then clear it. No execution or console replacement. |
| Add `// 🪶` and a newline before an error | The underline, jump and hover still agree after UTF-8 to UTF-16 conversion. |
| Delay a check, edit twice, switch examples and press Run | Only the newest applicable result appears. Run uses its own snapshot. Background work never builds an unbounded queue. |
| Compare analysis and compilation | Front-end diagnostics agree for identical inputs. Analysis emits no module. Backend-only errors and runtime defects remain Run results. |
| Inspect shadowed names, destructured bindings, generic calls and functions with effects | Each fact points to the correct occurrence. Signatures retain required capabilities and failures. Invalid source produces no stale or speculative facts. |
| Exercise desktop and mobile | Verify keyboard, touch, composition, wrapping, horizontal scroll, light and dark themes, copy, reset, diagnostics and popover dismissal in Chromium and WebKit. |

Measure cold startup, warm check latency, edit-to-result latency, Run queue delay, response bytes and retained memory over repeated edits. Compare automatic checks off, `compile` and `analyze` on all five presets and a larger valid program. Record browser, hardware and sample counts. If checking disrupts typing or Run, keep checks on demand until the check-only path resolves the regression.

Follow [compiler testing](../../compiler/TESTING.md) for the driver, wire format and browser worker. Run the website checks, build and generated-page validation in `tero-site`. Each stage must remain usable without the next one.

## Reference and decision record

- [Bindings](../../spec/reference/08-bindings.md): `[bindings.let.notype]`, `[bindings.let.pattern]`.
- [Functions](../../spec/reference/10-functions.md): `[functions.declaration.annotated]`, `[functions.lines.position]`.
- [Capabilities](../../spec/reference/11-capabilities-and-handlers.md) and [failures](../../spec/reference/12-failures.md): `[capabilities.needs.complete]`, `[failures.fails.complete]`.
- [Lexical structure](../../spec/reference/03-lexical-structure.md): `[lexical.number.grouping]`. [Annex B](../../spec/reference/B-diagnostics.md) describes the diagnostic catalogue. The chapter text governs each rule.

15 December 2026 · Draft opened for review. The browser already exposes diagnostic spans, while the compiler keeps type information internal. These stages let readers use diagnostics before the analysis interface is available. No language change or acceptance is recorded.
