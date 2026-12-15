import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { test } from "node:test";
import { buildOracle } from "../lexer/oracle.mjs";
import { parse } from "./run.mjs";

const here = import.meta.dirname;
const compiler = resolve(process.env.COMPILER ?? `${here}/../../../../tero-compiler/compiler`);
const oracle = buildOracle(compiler, join(here, "oracle.rs"),
  ["tero_base", "tero_lexer", "tero_ast", "tero_parser"]);
const diagnostic = row => /^(rule|undecided) /.test(row);

async function compare(input, issue, mode = "source") {
  const expected = execFileSync(oracle, [mode], { input, encoding: "utf8" }).trimEnd().split("\n").filter(Boolean);
  const actual = await parse(input, ["project", "module"].includes(mode) ? "build" : mode);
  if (issue) {
    assert.deepEqual(actual.filter(diagnostic), expected.filter(diagnostic));
    assert.ok(actual.some(row => row.startsWith(`rule ${issue} `)));
    return;
  }
  assert.deepEqual(actual.filter(diagnostic), []);
  for (let i = 0; i < Math.max(actual.length, expected.length); i++) {
    assert.equal(actual[i], expected[i], `row ${i}: ${actual[i]} vs ${expected[i]}`);
  }
}

for (const expr of [
  "1i + 2i * 3i - 4i / 5i", "not (a and b) or c", "-a - -b - c",
  "a < b and c >= d", "read().item.amount", "Array.empty<Option<Int>>()",
  "items |> append(%, 1i) |> count(%)", "Point { x, y: -2i }",
  "Option.Some { value: [1i, ...rest] }", '#{"a": 1i, "π": 2i}', "#[true, false]",
  "try load(path)", "catch read()", "()", "@2026-12-14",
]) test(`[expressions.precedence.table] ${expr}`, () => compare(`let value = ${expr};`));

for (const [rule, expr] of [
  ["expressions.pipe.two_steps", "x |> f(%)"],
  ["expressions.pipe.placeholder", "x |> f() |> g(%)"],
  ["expressions.pipe.placeholder", "x |> f(%, %) |> g(%)"],
  ["expressions.pipe.placeholder_depth", "x |> f(g(%)) |> h(%)"],
  ["expressions.pipe.placeholder_outside", "f(%)"],
  ["expressions.pipe.steps", "x |> y |> f(%)"],
  ["expressions.precedence.pipe_step", "x |> f(%) |> g(%) + 1i"],
  ["expressions.logic.no_mixing", "x and y or z"],
  ["expressions.precedence.chained_comparison", "x < y < z"],
  ["expressions.arithmetic.no_remainder", "x % y"],
  ["lexical.token.angle", "x >y"],
  ["lexical.comma.one_line", "read(a,)"],
  ["lexical.comma.multi_line", "[\n  1i\n]"],
]) test(`[${rule}] ${expr}`, () => compare(`let value = ${expr};`, rule));
for (const source of [
  'from "x" import { Example };\ntype Box<T> = { value: T };\nfn example(x: Int) -> Int { let a = x; return a; }',
  'type Id = brand String; type Maybe<T> = | Some { value: T } | None;',
  'needs Console fails Bad fn Box.map<T, U>(x: T, f: (T) => U) -> U { return f(x); }',
  'fn run() -> Unit { let _ = { return 2i; }; log(); }',
]) test(`[functions.declaration.form] ${source.slice(0, 32)}`, () => compare(source));

test("[lexical.end.semicolon] recover at the next declaration", async () => {
  const text = "fn bad() -> Int { return 1i } fn good() -> Int { return 2i; }";
  await compare(text, "lexical.end.semicolon");
  assert.ok((await parse(text)).includes(`FunctionDecl ${text.indexOf("fn good")} ${text.length}`));
});

for (const expr of [
  "match a { Option.Some { value } => value, Option.None => 0i }",
  "match x, y { [a, ...rest], true when a > 0i => { return rest; }, _, _ => [] }",
  "match x { ..=0i => false, 1i..=3i | 5i => true, _ => false }",
  'match s { "id_{id}" => id, _ => "" }',
  "match x { Box { item: Option.Some { value }, ... } => value, _ => 0i }",
  "Array.map(items, (item) => item.count * 2i)",
  "(x, _) => { let y = x; return y; }",
]) test(`[matching.match.expression] ${expr}`, () => compare(`let sample = ${expr};`));

test("[matching.match.expression] a bare variant before the arms", () =>
  compare("let result = match kind == Kind.Eof { true => 1i, false => 0i };"));

for (const [label, directory] of [
  ["parser", here], ["lexer", join(here, "../lexer")],
  ["cli", join(here, "../../0007-cli-builder/spike")],
  ["config", join(here, "../../0008-configuration-manager/spike")],
  ["programs", join(compiler, "programs")],
]) {
  for (const file of readdirSync(directory, { recursive: true }).filter(f => f.endsWith(".tero")).sort()) {
    const mode = basename(file) === "project.tero" ? "project" : basename(file) === "mod.tero" ? "module" : "source";
    test(`[notation.grammar] ${label}/${file}`, () =>
      compare(readFileSync(join(directory, file), "utf8"), undefined, mode));
  }
}


test("[machines.decl.form] work, transitions, guards and nested outcomes", () => compare(`
machine Flow() -> Machine<Unit, Event, Never> {
  start state Idle {
    on Event.Go => Active { n: 1i };
  }
  state Active { n: Int } {
    work catch read(n) {
      Result.Ok { ... } => match n { 0i => Done, _ => stay set { count: n } },
      Result.Err { ... } => Done,
    }
    on Event.Go when n > 0i => stay;
    after delay => Done;
  }
  final state Done;
}
`));

test("[notation.grammar] conformance fixture", () =>
  compare(readFileSync(join(compiler, "conformance/fixtures.tero"), "utf8")));
test("[host.test.property] suites, tests and generated arguments", () => compare(`
suite Values(x: Int) {
  "positive" { Expect.equal(x > 0i, true); }
}
test "range" { check Values(any 1i..=9i); }
integration test "array" { check Items(any Array<Decimal>, 1i); }
`, undefined, "test"));

test("[lexical.end.semicolon] retain good declarations between errors", async () => {
  const input = "let first = 1i\nfn ok() -> Unit { return (); }\nlet last = 2i";
  const rows = await parse(input);
  assert.deepEqual(rows, ["rule lexical.end.semicolon 12 14", "FunctionDecl 15 45",
    "Return 33 43", "Literal 40 42", "rule lexical.end.semicolon 57 59"]);
});
