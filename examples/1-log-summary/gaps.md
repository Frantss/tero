# Benchmark 1, Log summary: gaps

The program is in `app/` (entry point and exit codes) and `summary/` (line parsing, counting, streaming, report). Program source without tests: 211 lines, plus 33 lines of project and module files. It reads each file through its own capability `LogLines`, whose handler `file_lines` opens the file in setup and closes it in `cleanup`. A recursive tail call reads one line at a time.

## 1. Missing forms

1. **No way to skip a template placeholder.** A template binds every `{name}` (9.8). An interpolation holds only a `snake_name`, and `_` isn't a name ([lexical.name.wildcard]). An unused binding is a compile error ([names.unused.binding]). So `"{stamp} {level_name} {message}"` has to use `stamp`. The program checks it with `Instant.from`. A program that doesn't care about the time stamp has no way to write the pattern.
2. **No grammar for tests.** `test`, `integration test`, `suite`, `check`, `any` and the case form `"name" { ... }` are in chapter 18 only as prose and examples. Annex A has none of them. Where the `needs` line of a suite goes isn't stated. I wrote it directly above `suite`, as for a function.
3. **No way to read what a standard fake wrote.** [host.test.outcomes] says a capability that can't read back is checked through a test-only capability that reads the fake world. `fake_console(input)` is configured only by its arguments, and no reader for its output is defined. The test can't check the printed report. The tests check `Tally.render` and the exit code instead.
4. **No way to describe a file that exists but can't be read in `fake_fs`.** Its argument type isn't given. I assumed `Map<String, String>`, which can only model a missing file. The `Denied` and `Broken` arms in `run` have no test.
5. **No production for a source file or for a declaration** (A.8). I followed [modules.import.top]: imports first, then declarations.
6. **No library form for streaming a file.** Chapter 16 leaves the file capability open ([host.capability.names]), including "reading a file line by line". I assumed handle-based operations and wrote my own handler so that `cleanup` closes the file when a read fails.

## 2. Unclear or conflicting rules

1. **[modules.uses.import] against [modules.path.standard] and [modules.uses.check].** Source files import `"@tero/host"` and test files import `"@tero/test"`. An import of a module that isn't in `uses` is a compile error. A `uses` entry must be a project module or a listed package. A standard module is neither, so it can't be listed and can't be imported. I left `uses` without `@tero` entries.
2. **[host.capability.module] is Open.** I assumed the path `"@tero/host"` for `Args`, `Fs`, `Console`, their failure types and the `native_` handlers.
3. **[matching.as.type] with a union error.** In `run`, the error type of `catch Tally.of_files(...)` is `FsFailure | SummaryFailure`. `Result.Err { error: FsFailure.NotFound { ... } | FsFailure.Denied { ... } | FsFailure.Broken { ... } as failure }` would give `failure` the type at that position. That type is the union, and a union can't be a parameter type ([failures.union.where]). So the one helper `fs_message(failure: FsFailure)` can't be written. I wrote one arm per variant.
4. **[failures.try.one_per_statement] and `catch`.** It's not stated whether a call marked `catch` counts as "a call that can fail" in a statement. It's also not stated whether the statements inside a `with ... { }` or `catch { }` block count toward the statement that holds the block. I kept every failing call in a statement of its own.
5. **[memory.scope.free] and [memory.scope.extent] (Open) against "larger than memory".** [functions.tail.guaranteed] promises constant stack for `Tally.read_lines`. No rule says the `Tally` and the line `String` of each finished call are freed before the next call. Tero has no heap, and a value lives until its scope ends. So it isn't clear that streaming a file larger than memory runs in bounded memory. [memory.reuse.in_place] says only "may".
6. **[host.test.form] and failures in tests.** A test body uses `try Tally.of_files(...)`, which can fail with `FsFailure` and `SummaryFailure`. The 18.4 example does the same, but no rule says which failures a test may end with, or how such a failure is reported.
7. **[expressions.comparison.collections] (Open).** `Expect.equal` on a whole `Tally` compares a `Map` field. The test assumes maps compare by content.
8. **[expressions.comparison.string_order] (Open).** `MessageCount.before` breaks ties between equal counts with `<` on messages. The order of tied messages in the report then depends on an undecided rule.
9. **[matching.template.empty] (Open).** It's unknown whether `"T ERROR "` (empty message) or `"T  ERROR x"` (two spaces) matches `"{stamp} {level_name} {message}"`.
10. **[types.record.spread.form] (Open).** I put `...tally` first in every record value.
11. **[lexical.comma.breaking] with a multi-line argument.** `with fake_fs(#{` ... `});` has its `(` and `)` on different lines, so the one-argument list counts as multi-line and needs a trailing comma. I wrote the map on its own lines inside the call, with `},` and then `);`.
12. **[types.subtype.none] and union-typed Results.** Comparing a `Result<Tally, FsFailure | SummaryFailure>` with `Result.Err { error: FsFailure.NotFound { ... } }` needs a value of one member to stand for the union. No rule says it can. The test uses `try catch<FsFailure>` so that the error type is `FsFailure` alone.

## 3. Standard library assumed

1. `Args.all() -> Array<String>`: the command-line arguments, without the program name.
2. `Console.print(text: String) -> Unit`: writes the text and a line break to standard output. Can't fail.
3. `Console.print_error(text: String) -> Unit`: writes the text and a line break to standard error. Can't fail.
4. `Fs.open(path: String) -> File`, `fails FsFailure`: opens a file for reading.
5. `Fs.read_line(file: File) -> Option<String>`, `fails FsFailure`: the next line without its line end, or `Option.None` at the end of the file.
6. `Fs.close(file: File) -> Unit`: closes the file. Can't fail.
7. `type File`: an opaque handle from the host module.
8. `type FsFailure = | NotFound { path: String } | Denied { path: String } | Broken { path: String, reason: String };`: why a file operation failed.
9. `native_args() -> Args`, `native_fs() -> Fs`, `native_console() -> Console`: the host handlers ([host.entry.handler_names]). Their setup can't fail.
10. `fake_args(arguments: Array<String>) -> Args`: gives these arguments.
11. `fake_fs(files: Map<String, String>) -> Fs`: path to content. A path that isn't a key fails with `FsFailure.NotFound { path }`.
12. `fake_console(input: Array<String>) -> Console`: gives these input lines and drops output.
13. `Expect.equal<T>(actual: T, expected: T) -> Unit`, `fails ExpectFailure`: fails when the values differ.
14. `Map.update<K, V>(map: Map<K, V>, key: K, missing: V, change: (V) => V) -> Map<K, V>`: puts `missing` under a new key, or applies `change` to the value already there.
15. `Map.to_array<K, V, T>(map: Map<K, V>, convert: (K, V) => T) -> Array<T>`: one item per entry. Order isn't specified ([types.map.order]).
16. `Array.sort<T>(items: Array<T>, before: (T, T) => Bool) -> Array<T>`: a stable sort. `before(a, b)` is true when `a` goes before `b` ([prelude.ordering.compare] is Open).
17. `Array.take<T>(items: Array<T>, count: Int) -> Array<T>`: the first `count` items, or all items when there are fewer.
18. `Array.length<T>(items: Array<T>) -> Int`: the number of items.
19. `Array.reduce<T, R>(items: Array<T>, initial: R, combine: (R, T) => R) -> R`: folds from the first item to the last.
20. `Array.map` and `Array.filter` as in [prelude.array.map], with the item array first.
21. `String.join(items: Array<String>, separator: String) -> String`: named in [expressions.arithmetic.strings].
22. `Instant.from` ([prelude.time.from]) and `NonZero.from` ([prelude.nonzero.signature]), as specified.

## 4. Friction

1. Principle 6, clear at a glance: `let stamp_read = catch Instant.from(stamp);` exists only because the template must bind `stamp` and every binding must be used (gap 1.1). It turned out to be a useful check, but the language forced it.
2. Principle 9, beautiful: `with fake_fs(` / `#{` / `},` / `);` in `tally_test.tero`. One map argument needs an extra level of nesting and a trailing comma (gap 2.11).
3. Principle 5, one way: `run` has three `Result.Err { error: FsFailure.... }` arms that differ only in their text, because `as` on a union position can't feed a helper (gap 2.3).
4. Principle 8, predictable cost: `|> Map.to_array(...) |> Array.sort(...) |> Array.take(%, 10i)` copies and sorts every distinct error message to keep ten. The line doesn't show this cost, and the map of messages grows with the input, so "larger than memory" holds only while distinct messages fit.
5. Principle 4, each line stands on its own: `let read = try catch<FsFailure> Tally.of_files(["api.log", "missing.log"]);` in a test. A test can't use `match`, so checking which failure happened needs `try catch<...>`, which is hard to read at a glance.
6. Principle 6: `let percent = count * 100i / value;` and the three `let ..._share` lines in `Tally.render` exist only because interpolation can't hold a call. This is the intended trade-off, but it adds four lines to a 20-line function.

## Mistakes to prevent

| Mistake | Result in this program | Rule |
|---|---|---|
| Ignoring a file that couldn't be read | Compile error. `Tally.of_files` fails with `FsFailure`. An unmarked call is an error, `main` can't fail, and the `match` in `run` must cover every `FsFailure` variant. The process can still exit 0 after a read failure only if `run` maps an arm to `ExitCode.Success`, which the language doesn't prevent. | [failures.try.marked], [failures.fails.complete], [host.entry.signature], [matching.coverage.unions] |
| Reading past the end of an array | Impossible to write. There is no index form. Arrays are taken apart with `[path, ...rest]` and `[]`, and `Array.get` gives an `Option`. | [expressions.form.no_index], [matching.array.forms], [matching.coverage.arrays] |
| Dividing by zero on empty input | Compile error. `/` takes a `NonZero<Int>` divisor, so `Tally.share` must match `NonZero.from(total)` and handle `Option.None`. | [expressions.arithmetic.divisor], [types.nonzero.form] |
| A line format that isn't handled | Compile error for each kind of line: `Line` and `Level` are sum types, every `match` must cover them, and `_` can't stand for variants, so a new kind of line breaks `Tally.add`. Neither for raw text: the `String` match needs a `_` arm, and the language doesn't stop a program from mapping that arm to `Line.Blank` and dropping lines silently. | [matching.coverage.complete], [matching.coverage.no_wildcard_variants], [matching.coverage.wildcard_numbers] |
