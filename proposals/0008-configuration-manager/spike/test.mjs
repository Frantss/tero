import assert from "node:assert/strict";
import { test } from "node:test";
import { invoke } from "./run.mjs";

const url = "https://example.test/db";
const load = ["load", "-f", "json"];
const check = ["check", "--format=json"];
const lookup = vars => key => Object.hasOwn(vars, key) ? vars[key] : undefined;

async function report(args, host = {}) {
  const result = await invoke(args, host);
  assert.equal(result.stderr, "");
  const data = JSON.parse(result.stdout);
  assert.equal(data.version, 1);
  assert.equal(result.code, data.ok ? 0 : 1);
  return data;
}

test("five pinned Varlock 1.26.0 outcomes, with stricter suppression of sensitive data", async () => {
  const vars = { DATABASE_URL: url };
  for (const [env, problem, expected] of [
    [{}, "DATABASE_URL", [3000, "dev", true]],
    [vars, null, [3000, "dev", true]],
    [{ ...vars, PORT: "70000" }, "PORT", [undefined, "dev", true]],
    [{ ...vars, APP_ENV: "unknown" }, "APP_ENV", [3000, undefined, true]],
    [{ ...vars, PORT: "8080", ENABLE_REGISTRATION: "false" }, null, [8080, "dev", false]],
  ]) {
    const data = await report(load, { lookup: lookup(env) });
    assert.equal(data.ok, problem === null);
    const errors = data.items.filter(item => item.code).map(item => item.key);
    assert.deepEqual(errors, problem === null ? [] : [problem]);
    assert.deepEqual(data.items.slice(0, 3).map(item => item.value), expected);
    assert.equal("value" in data.items[3], false);
  }
});

test("CLI and schema inspection avoid unnecessary host reads", async () => {
  const blocked = () => assert.fail("unexpected host read");
  const host = { lookup: blocked, readSchema: blocked, readValues: blocked };
  for (const args of [["--help"], ["--describe"], ["check", "--help"], ["--version"]]) {
    assert.equal((await invoke(args, host)).code, 0);
  }
  const data = await report(["describe", "-f", "json", "-v"], {
    ...host, readSchema: () => "# @type=enum(a,b) @sensitive=false\r\nKEY=a\r\nNEXT=secret",
  });
  assert.deepEqual(data.items[0], {
    key: "KEY", type: "enum", choices: ["a", "b"], sensitive: false, required: false, line: 2,
  });
  assert.equal(data.items[1].sensitive, true);
  assert.equal(JSON.stringify(data).includes("secret"), false);
});

test("process overrides file overrides defaults; an empty override never falls back", async () => {
  const reads = [];
  const data = await report([...load, "--file", "test.env"], {
    readValues: path => {
      assert.equal(path, "test.env");
      return "PORT=6000\nAPP_ENV=test\nDATABASE_URL=https://example.test/";
    },
    lookup: key => {
      reads.push(key);
      return lookup({ PORT: "8080", DATABASE_URL: "" })(key);
    },
  });
  assert.deepEqual(reads, ["PORT", "APP_ENV", "ENABLE_REGISTRATION", "DATABASE_URL"]);
  assert.deepEqual(data.items.map(r => r.source), ["environment", "file", "schema", "environment"]);
  assert.equal(data.items[0].value, 8080);
  assert.equal(data.items[1].value, "test");
  assert.equal(data.items[3].code, "EMPTY");
});

test("one report includes all invalid inputs, no echoes, even in verbose output", async () => {
  const bad = { PORT: "70000", APP_ENV: "unsupported", ENABLE_REGISTRATION: "yes", DATABASE_URL: "CANARY" };
  const data = await report([...check, "-v"], { lookup: lookup(bad) });
  assert.deepEqual(data.items.map(r => r.line), [5, 8, 11, 14]);
  assert.ok(data.items.every(r => r.code === "INVALID_VALUE" && !("value" in r)));
  for (const secret of ["https://canary.invalid/CANARY", "CANARY"]) {
    for (const args of [["check", "-v"], ["load", "-v"], load, check]) {
      const result = await invoke(args, { lookup: lookup({ DATABASE_URL: secret }) });
      assert.doesNotMatch(result.stderr + result.stdout, /canary|https:/i);
      assert.equal(result.code, secret === "CANARY" ? 1 : 0);
    }
  }
});

test("schema errors report their line before environment access", async () => {
  for (const [text, line, code] of [
    ["# @sensitve\nTOKEN=CANARY", 1, "UNKNOWN_DECORATOR"],
    ["# @defaultRequired\nKEY=value", 2, "MISSING_HEADER_END"],
    ["KEY=a\nKEY=b", 2, "DUPLICATE_KEY"],
    ["# @type=enum(a,,b)\nKEY=a", 1, "BAD_ENUM"],
    ["# @type=string @type=port\nKEY=a", 1, "DUPLICATE_TAG"],
    ["1KEY=a", 1, "BAD_ASSIGNMENT"],
    ["KEY=op(CANARY)", 1, "UNSUPPORTED_VALUE"],
    ['KEY="CANARY"', 1, "UNSUPPORTED_VALUE"],
  ]) {
    const data = await report(check, {
      readSchema: () => text, lookup: () => assert.fail("environment access"),
    });
    assert.deepEqual(data.error, { source: "schema", line, code });
    assert.doesNotMatch(JSON.stringify(data), /CANARY/);
  }
});

test("values files cannot introduce new declarations or policy", async () => {
  for (const [text, code] of [
    ["PORT=1\nPORT=2", "DUPLICATE_KEY"],
    ["OTHER=1", "UNKNOWN_KEY"],
    ["# @sensitive=false\nDATABASE_URL=CANARY", "BAD_ASSIGNMENT"],
  ]) {
    const data = await report([...load, "-p", "file"], { readValues: () => text });
    assert.equal(data.error.source, "file");
    assert.equal(data.error.code, code);
    assert.doesNotMatch(JSON.stringify(data), /CANARY/);
  }
});

test("references follow the selected sources and never downgrade sensitivity", async () => {
  const readSchema = () => [
    "# @defaultSensitive=false", "# ---", "A=$B", "B=$C", "C=public",
    "# @sensitive", "TOKEN=CANARY", "# @sensitive", "COPY=$TOKEN",
    "LEAK=$COPY", "LOOP=$SELF", "SELF=$LOOP", "UNKNOWN=$NO_SUCH_KEY",
  ].join("\n");
  const data = await report(load, { readSchema, lookup: lookup({ C: "override" }) });
  assert.deepEqual(data.items.slice(0, 3).map(item => item.value), ["override", "override", "override"]);
  assert.deepEqual(data.items.slice(5).map(item => item.code),
    ["SENSITIVE_REFERENCE", "CYCLE", "CYCLE", "UNKNOWN_REFERENCE"]);
  assert.doesNotMatch(JSON.stringify(data), /CANARY/);
});
