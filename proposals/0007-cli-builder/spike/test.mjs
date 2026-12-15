import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { compile, run } from "./run.mjs";

const source = (file) => readFileSync(new URL(file, import.meta.url), "utf8");
const config = source("project/app/main.tero");
const repeat = source("repeat.tero");

async function success(args, app) {
  const result = await run(args, app);
  assert.equal(result.code, 0, result.stderr);
  assert.equal(result.stderr, "");
  return result.stdout;
}

test("nested routing and literal positional arguments", async () => {
  assert.equal(await success(["schema", "show", "PORT"]), "show PORT\n");
  assert.equal(await success(["schema", "show", "--", "--help"]), "show --help\n");
  assert.match(await success(["schema"]), /show  Look up a key/);
  assert.equal(await success(["--version"]), "0.1\n");
});

test("alias, choice and repeatable options share one argument vector", async () => {
  const args = ["check", "-p", "one", "--format=json", "-v", "--file=a=b", "--file="];
  assert.equal(await success(args), "check json true\nfile:one\nfile:a=b\nfile:\n");
  assert.equal(await success(["check", "-f", "table"]), "check table false\n");
});

test("the first -- forwards the exact remaining tokens without interpreting them", async () => {
  const args = ["tool", "--help", "a b", "", "--", "--describe", "\\\"", "é", "{name"];
  assert.equal(await success(["run", "--", ...args]), args.map(arg => `arg:${arg}\n`).join(""));
});

test("changing the default once changes parsing, help and machine output", async () => {
  const swapped = config.replace(
    /Label \{ text: "table".*\n    \[Label \{ text: "json".*\],/,
    'Label { text: "json", value: Format.Json },\n    [Label { text: "table", value: Format.Table }],',
  );
  for (const [app, label] of [[config, "table"], [swapped, "json"]]) {
    assert.equal(await success(["check"], app), `check ${label} false\n`);
    assert.ok((await success(["check", "-h"], app)).includes(`default: ${label}`));
    const [tag, version, command] = JSON.parse(await success(["check", "--describe"], app));
    assert.deepEqual([tag, version, command[1]], ["cli", 1, ["config", "check"]]);
    assert.equal(command[3][0][3], label);
    assert.deepEqual(command[3][0][4].toSorted(), ["json", "table"]);
  }
});

test("description visits the entire tree and escapes metadata", async () => {
  const app = config.replace("Output format", 'Output \\"format\\"\\nline two');
  const [, , [, , , children]] = JSON.parse(await success(["--describe"], app));
  assert.equal(children[0][3][0][5], 'Output "format"\nline two');
  assert.equal(children[1][3][0][0], "forward");
  assert.deepEqual(children[2][3][0][1], ["config", "schema", "show"]);
});

test("bad input stays off stdout and raw rejected tokens stay off stderr", async () => {
  for (const [args, message] of [
    [["unknown-value"], "config: unknown_command at 0"],
    [["schema", "show"], "config schema show: required key"],
    [["schema", "show", "key", "another"], "config schema show: extra_positional at 3"],
    [["check", "--secret=canary"], "config check: unknown_option at 1"],
    [["check", "-f", "canary"], "config check: invalid_choice --format at 2"],
    [["check", "--format=canary"], "config check: invalid_choice --format at 1"],
    [["check", "-f", "-v"], "config check: missing_value --format at 1"],
    [["check", "-v", "--verbose"], "config check: duplicate --verbose at 2"],
    [["check", "--verbose=canary"], "config check: unexpected_value --verbose at 1"],
    [["check", "-f", "table", "--format=json"], "config check: duplicate --format at 3"],
    [["check", "--", "--help"], "config check: extra_positional at 2"],
    [["run", "--"], "config run: required argv at 1"],
  ]) {
    assert.deepEqual(await run(args), { code: 2, stdout: "", stderr: `${message}\n` });
  }
});

test("invalid definitions in unselected commands block even help", async () => {
  for (const [before, after, code] of [
    ['"-v"', '"-f"', "duplicate_field"],
    ['"-p"', '"-h"', "invalid_field"],
    ['"json"', '"table"', "invalid_field"],
    ['name: "run"', 'name: "check"', "duplicate_command"],
    ["fields: [args]", 'fields: [args, forward("tail", "more")]', "duplicate_forward"],
  ]) {
    const result = await run(["schema", "--help"], config.replace(before, after));
    assert.equal(result.code, 1);
    assert.equal(result.stdout, "");
    assert.ok(result.stderr.includes(code), result.stderr);
  }
});

test("a second application returns a record with a custom parsed integer", async () => {
  assert.equal(await success(["hi", "--times=2", "--suffix", "!"], repeat), "hihi!\n");
  assert.equal(await success(["-n", "1", "hi"], repeat), "hi\n");
  for (const args of [["hi"], ["hi", "-n", "bad"], ["hi", "-n", "11"]]) {
    assert.equal((await run(args, repeat)).code, 2);
  }
  assert.match(await success(["--help"], repeat), /--times/);
});

test("a stored builder cannot use Console [capabilities.lambda.escape]", () => {
  const effectful = config.replace("build: (values) => Option.Some { value: Action.Run { argv: many(values, args) } }",
    'build: (values) => { Console.print("effect"); return Option.Some { value: Action.Run { argv: many(values, args) } }; }');
  const built = compile([], effectful);
  assert.equal(built.ok, false);
  assert.ok(built.diagnostics.some(d => d.rule === "capabilities.lambda.escape"), JSON.stringify(built.diagnostics));
});
test("completion reads nested names and declared choices without dispatch", async () => {
  assert.equal(await success(["--complete", "s"]), "schema\n");
  assert.equal(await success(["schema", "--complete", "s"]), "show\n");
  assert.equal(await success(["check", "--complete", "--format=j"]), "--format=json\n");
});

test("an application changes the command exit code, but cannot override inspection", async () => {
  const app = config.replace("return ExitCode.Success;", "return ExitCode.Failure { code: 7i };");
  assert.equal((await run(["check"], app)).code, 7);
  assert.equal((await run(["check", "--help"], app)).code, 0);
  assert.equal((await run(["check", "--describe"], app)).code, 0);
});

test("an unhandled action fails compilation [matching.coverage.complete]", () => {
  const incomplete = config.replace("type Action =", "type Action = | NewCommand");
  const built = compile([], incomplete);
  assert.equal(built.ok, false);
  assert.ok(built.diagnostics.some(d => d.rule === "matching.coverage.complete" && d.message.includes("NewCommand")));
});
