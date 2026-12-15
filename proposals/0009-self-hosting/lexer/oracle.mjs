import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after } from "node:test";

export function buildOracle(compiler, source, crates) {
  const temp = mkdtempSync(join(tmpdir(), "tero-lex-"));
  after(() => rmSync(temp, { recursive: true, force: true }));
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
${crates.map(name => `${name} = { path = ${pathFor(name)} }`).join("\n")}
`);
  writeFileSync(join(temp, "oracle.rs"), readFileSync(source));
  execFileSync("cargo", ["build", "--offline", "--quiet", "--manifest-path", join(temp, "Cargo.toml"),
    "--target-dir", temp], { cwd: compiler });
  return join(temp, "debug/oracle");
}
