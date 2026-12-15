import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { after, test } from "node:test";
import { lex } from "./run.mjs";

const here = import.meta.dirname;
const compiler = resolve(process.env.COMPILER ?? `${here}/../../../../tero-compiler/compiler`);
const temp = mkdtempSync(join(tmpdir(), "tero-lex-"));
after(() => rmSync(temp, { recursive: true, force: true }));
const read = path => readFileSync(path, "utf8");
const pathFor = crate => JSON.stringify(join(compiler, "crates", crate));
writeFileSync(join(temp, "Cargo.toml"), `
[package]
name = "oracle"
version = "0.0.0"
edition = "2024"
[[bin]]
name = "oracle"
path = "oracle.rs"
[dependencies]
tero_base = { path = ${pathFor("tero_base")} }
tero_lexer = { path = ${pathFor("tero_lexer")} }
`);
writeFileSync(join(temp, "oracle.rs"), read(join(here, "oracle.rs")));
execFileSync("cargo", ["build", "--offline", "--quiet", "--manifest-path", join(temp, "Cargo.toml"),
  "--target-dir", temp], { cwd: compiler });

const diagnostic = row => /^(rule|undecided) /.test(row);
async function compare(text, mode = "source") {
  const expected = execFileSync(join(temp, "debug/oracle"), [mode], { input: text, encoding: "utf8" })
    .trimEnd().split("\n");
  const actual = await lex(text, mode);
  const tokens = actual.filter(row => !diagnostic(row));
  const issues = actual.filter(diagnostic);
  const ordered = [...tokens, ...issues];
  for (let i = 0; i < Math.max(expected.length, ordered.length); i++) {
    assert.equal(ordered[i], expected[i], `row ${i}: ${ordered[i]} vs ${expected[i]}`);
  }
  return { tokens, issues };
}

test("[lexical.source.encoding] byte offsets after Unicode trivia", async () => {
  const { tokens } = await compare("// π\nlet size = 1_024i;");
  assert.deepEqual(tokens, [
    "Keyword 6 9 true 1 1", "SnakeName 10 14 true 1 1", "Punct 15 16 true 1 1",
    "Int 17 23 true 1 1", "Punct 23 24 false 1 1", "Eof 24 24 false 1 1",
  ]);
});

const chapter = read(join(here, "../../../spec/reference/03-lexical-structure.md"));
let ordinal = 0;
for (const match of chapter.matchAll(/^```tero\n\/\/ (Valid|Invalid: \[([^\]]+)\])\n([\s\S]*?)^```/gm)) {
  const [, title, rule, text] = match;
  test(`chapter 3 #${++ordinal} ${title} [lexical.token.list]`, async () => {
    const { issues } = await compare(text);
    const later = /^lexical\.(comma\.|end\.|interpolation\.printable)/.test(rule);
    assert.deepEqual(issues.map(row => row.split(" ")[1]), rule && !later ? [rule] : []);
  });
}
assert.ok(ordinal >= 29);

for (const [id, text] of [
  ["lexical.token.list", ""],
  ["lexical.token.longest", "+ - * / == != < <= > >= = => -> |> % | . .. ..= ... , ; : ( ) { } [ ] #{ #[ 1i..=2i"],
  ["lexical.name.forms", "x2 a_2 A T InvoiceId _ _foo a__b Mixed_Name badCase"],
  ["lexical.name.acronym", "HTTPServer"],
  ["lexical.source.encoding", "\uFEFF// 𐀀π中\n\"🚀\";"],
  ["lexical.space.tab", "a\t\tb\r\nc"],
  ["lexical.number.bases", "0xffi 0b10i 1.2e-3f 1e2f 12 i 42foo 42.0x 5.d"],
  ["lexical.number.range", "1.2345678901234567890123456789d"],
  ["lexical.source.line_end", "// x\r\nfn"],
  ["lexical.name.letters", "café π2"],
  ["lexical.time.fraction", "@12:00:00.1234567890"],
  ["lexical.number.range", "-9_223_372_036_854_775_808i 9_223_372_036_854_775_809i"],
  ["lexical.number.leading_zero", "01i 1.2_3d 1.2i"],
  ["lexical.string.quotes", '"unterminated'],
  ["lexical.string.escapes", String.raw`"\\ \" \n \t \{ // {invoice.id}"`],
  ["lexical.string.brace", '"{name" "}" "{ x }" "{x + y}"'],
  ["lexical.time.form", "@09:00:30.250 @25:00 @2026-12-14T09:00:00+01:00 @bad"],
]) test(`[${id}] ${JSON.stringify(text)}`, () => compare(text));

for (const mode of ["source", "test", "build"]) {
  test(`[lexical.name.keyword] ${mode}`, () => compare(
    "test integration suite check any project module fn for else with cleanup", mode));
}

for (const dir of [here, resolve(here, "../../0007-cli-builder/spike"),
  resolve(here, "../../0008-configuration-manager/spike"), join(compiler, "programs"),
  join(compiler, "conformance")]) {
  const files = basename(dir) === "conformance" ? ["fixtures.tero"] : readdirSync(dir, { recursive: true });
  for (const name of files.filter(file => file.endsWith(".tero")).sort()) {
    const mode = ["project.tero", "mod.tero"].includes(basename(name)) ? "build" : "source";
    test(`[lexical.token.list] ${basename(dir) === "spike" ? basename(resolve(dir, "..")) : basename(dir)}/${name}`, async () => {
      const { issues } = await compare(read(join(dir, name)), mode);
      assert.deepEqual(issues, []);
    });
  }
}
