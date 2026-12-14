# Benchmark 3, expression parser: gaps

Program: `expression/parser.tero` (190 lines), `expression/evaluate.tero` (43), `app/calculate.tero` (78), `app/main.tero` (7). That is 318 lines, not about 200. Most of the extra lines come from the rules in friction items 1 to 3.

## 1. Missing forms

1. **No form for a code point.** The Reference says a String "is read by code point" ([types.string.utf8]), but there is no code-point type and no literal for one. The program uses one-code-point Strings, from an assumed `String.code_points`. A String can hold zero or many code points, so the type does not show that each item is one code point.
2. **No form to say "the rest of the array, which I don't use".** `[first, ...rest]` with `rest` unused is a compile error ([names.unused.binding]), and `[first, ...]` is not in the grammar ([matching.array.rest_position] is Open). To test the first code point, the program uses `Array.get(items, 0i)` and matches the Option.
3. **No host module path.** [host.capability.module] is Open. The program imports `Args`, `Console`, `native_args` and `native_console` from `"@tero/host"`. This path is assumed.
4. **No way to read what a fake console printed.** [host.test.fakes] gives `fake_console(input)`, and [host.test.outcomes] says a capability that can't read back is checked through a test-only capability. `@tero/test` defines none for Console. The `run` tests check only the exit code. The printed message is checked through the pure function `calculate`.
5. **No form to report a defect on purpose** ([memory.defect.explicit] is Open). This program did not need one, because every case is data.

## 2. Unclear or conflicting rules

1. **[types.decl.recursive]: a sum type whose variant holds the same type.** The rule allows a type to refer to itself through `Array`, `Map`, `Set` or `Option`, and forbids a record that contains itself directly. It says nothing about `Expr.Binary { left: Expr, right: Expr }`, which is the core of this benchmark. The program writes the direct form, because the other variants end the recursion. If the direct form is not allowed, every tree must wrap children in `Option` or `Array`, and then the empty case can be written.
2. **[failures.try.one_per_statement] and match arms.** It is not clear if a `match` whose arms each hold one `try` counts as one statement with several calls that can fail. The `catch { ... }` example shows that statements inside a nested block count on their own. So the program puts each such arm in a block: `=> { return try Expr.unary(after); },`.
3. **[matching.coverage.sole_name] next to another variant arm.** In `Result.Ok { value } => ..., Result.Err { error } => ...`, `error` names a sum-type value. The program reads this as allowed, because no other arm tests a variant at the `error` position ([matching.coverage.position]). An example of this exact form would settle it.
4. **[types.equality.decimal] is Open, and it decides the tests.** `Decimal.parse("10.0")` times `Decimal.parse("1.2")` gives a scale of 2. The test expects `12.00d`. If `12.0d == 12.00d`, the scale does not matter. If not, every Decimal test depends on how the parse function and `*` keep the scale.
5. **[modules.uses.check] and standard modules.** `uses` entries must be project modules or packages listed in the project file. `"@tero/host"` and `"@tero/test"` are neither, and `@tero` must not be a package ([modules.path.tero_reserved]). The program leaves them out of `uses`. [modules.path.standard] mentions only `"@tero/build"`.
6. **[matching.guard.effects] and function values.** `take_while` calls the function value `keep` in a guard. A guard must use no capabilities, but a function value's capabilities belong to where it is written ([expressions.function.effects]). It is not clear whether such a guard is allowed when the caller's value uses a capability.
7. **[matching.template.empty] is Open.** The program does not know if `"=5"` matches `"{name}={number}"` with an empty name.
8. **Test fakes for `fake_console(input)` vs the world pattern.** The 18.4 example links a fake and an inbox through a machine (`MailWorld`). The standard `fake_console(input)` takes no world, so it is unclear how a test could ever read its output. See missing form 4.
9. **Generated `any Decimal` and defects.** [host.test.generation] generates numbers "within the type's limits". The property uses only negation, so it cannot overflow. A property that adds two generated Decimals could stop the run with a defect ([types.decimal.precision]). It is not clear whether a defect in a property case is reported as a failed case.

## 3. Assumed standard-library functions and types

1. `String.code_points(text: String) -> Array<String>`: splits the text into its code points, each one a String of one code point.
2. `String.join(items: Array<String>, separator: String) -> String`: joins the items with the separator between them (named in [expressions.arithmetic.strings]).
3. `String.is_letter(code_point: String) -> Bool`: true when the String is one code point with the Unicode Alphabetic property.
4. `Decimal.parse(text: String) -> Option<Decimal>`: reads digits with an optional `.` and fraction. Keeps the scale of the text. `Option.None` for any other text.
5. `Array.length<T>(items: Array<T>) -> Int`: the number of items.
6. `Array.drop<T>(items: Array<T>, count: Int) -> Array<T>`: the items after the first `count`. Gives `[]` when `count` is larger than the length.
7. `Array.get<T>(items: Array<T>, index: Int) -> Option<T>`: defined in [prelude.array.get_signature].
8. `Map.get<K, V>(map: Map<K, V>, key: K) -> Option<V>`: the value for the key, or `Option.None`.
9. `Map.insert<K, V>(map: Map<K, V>, key: K, value: V) -> Map<K, V>`: a new map with the key set to the value, replacing an old value.
10. `Args.list() -> Array<String>`: the command-line arguments, without the program name. Can't fail.
11. `Console.print(text: String) -> Unit`: writes the text and a line end to standard output. Can't fail.
12. `Console.print_error(text: String) -> Unit`: writes the text and a line end to standard error. Can't fail.
13. `native_args() -> Args` and `native_console() -> Console`: the host handlers ([host.entry.handler_names]), imported from `"@tero/host"`.
14. `Expect.equal<T>(actual: T, expected: T) -> Unit` with `fails ExpectFailure`: fails when the values differ, and the report shows the smallest part that differs.
15. `fake_args(arguments: Array<String>) -> Args` and `fake_console(input: String) -> Console`: standard fakes from `"@tero/test"` ([host.test.fakes]).
16. `ExpectFailure`: the failure type of checks, from `"@tero/test"`.

## 4. Friction

1. **Principle 9 and 4 against principle 1: block arms only to hold one `try`.** `Level.Sum => { return try Expr.level(Level.Product, cursor); },` A one-call arm needs a block and a `return`, only because of the doubt in unclear rule 2.
2. **Principle 6: every function used as a value is wrapped.** `take_while(cursor.rest, (code_point) => is_name_part(code_point), Array.empty<String>())`. [expressions.call.function_value] makes `is_name_part` itself not a value, so the lambda only repeats the name.
3. **Principle 5 and 6: catch-and-match per failure type.** `Answer.with_values`, `Answer.parsed` and `Answer.evaluated` are three functions that differ only in the failure type, because a `catch { ... }` block over three failure types gives a union whose match must list every variant of every type ([matching.coverage.unions]), and `as` on such a pattern has the union type ([matching.as.type]), so the program can't pass it to `ParseError.message`.
4. **Principle 6: a test can't name a hand-built value for "the parse failed".** No `match` in tests ([host.test.no_match]), so a test that needs the parsed tree as input to the evaluator can't get it out of the Result. The evaluator tests build trees by hand. This is fine for focus, but it adds about ten lines per test.
5. **Principle 9: `Cursor.advance(cursor, 1i)` is computed before the match** in `Expr.unary`, because arms that are not blocks can't hold a `let`. At the end of the text it gives a cursor whose column is one past the end. It is never read, but a reader must check that.

## Mistakes to prevent

| Mistake | Result in this program | Rule |
|---|---|---|
| A node kind that isn't handled | Compile error. `Expr.evaluate` matches every `Expr` variant by name. A new variant breaks the build. `_` can't stand for a variant. | [matching.coverage.complete], [matching.coverage.no_wildcard_variants], [matching.coverage.listed_variants] |
| An unknown variable treated as zero | Neither. `Map.get` gives an `Option`, so the missing case must be written ([types.null.none], [types.option.wrap], [matching.coverage.complete]). But `Option.None => 0.0d` is still valid code. The program fails with `EvalError.UnknownVariable`. | [types.null.none], [matching.coverage.complete] |
| A position that is off by one on non-ASCII text | Neither. The language has no index expression ([expressions.form.no_index]) and reads Strings by code point ([types.string.utf8]), so a byte offset can't be written with the language alone. But the column is plain `Int` arithmetic, so starting at 0 or counting a code point twice is still valid code. Correct counting depends on the assumed `String.code_points`. | [types.string.utf8], [expressions.form.no_index] |
