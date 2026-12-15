import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { join, resolve } from "node:path";
import { test } from "node:test";
import { buildOracle } from "../lexer/oracle.mjs";
import { parse } from "./run.mjs";

const here = import.meta.dirname;
const compiler = resolve(process.env.COMPILER ?? `${here}/../../../../tero-compiler/compiler`);
const oracle = buildOracle(compiler, join(here, "oracle.rs"),
  ["tero_base", "tero_lexer", "tero_ast", "tero_parser"]);
const diagnostic = row => /^(rule|undecided) /.test(row);

async function compare(input, issue) {
  const expected = execFileSync(oracle, { input, encoding: "utf8" }).trimEnd().split("\n").filter(Boolean);
  const actual = await parse(input);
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
  ["expressions.logic.no_mixing", "x and y or z"],
  ["expressions.precedence.chained_comparison", "x < y < z"],
  ["expressions.arithmetic.no_remainder", "x % y"],
  ["lexical.token.angle", "x >y"],
  ["lexical.comma.one_line", "read(a,)"],
  ["lexical.comma.multi_line", "[\n  1i\n]"],
]) test(`[${rule}] ${expr}`, () => compare(`let value = ${expr};`, rule));
