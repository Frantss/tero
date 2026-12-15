import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { runSource } from "../lexer/run.mjs";

const read = name => readFileSync(new URL(`${name}.tero`, import.meta.url), "utf8");
const main = read("main");
const modules = Object.fromEntries(["core", "expr", "types", "file", "blocks", "patterns", "effects", "machines", "testing", "pipes"].map(name => [`app/${name}.tero`, read(name)]));

export async function parse(text, mode = "source") {
  const rows = await runSource(text, mode, main, modules);
  return rows.filter(Boolean);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const text = new TextDecoder("utf8", { fatal: true, ignoreBOM: true }).decode(readFileSync(process.argv[2] ?? 0));
  for (const row of await parse(text, process.argv[3])) console.log(row);
}
