import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { run } from "../../0007-cli-builder/spike/run.mjs";

const read = name => readFileSync(new URL(name, import.meta.url), "utf8");
const main = read("main.tero");
const modules = Object.fromEntries(["input", "scan", "words", "strings", "time"].map(name =>
  [`app/${name}.tero`, read(`${name}.tero`)]));

export function lex(text, mode = "source") {
  return runSource(text, mode, main, {});
}

export async function runSource(text, mode, entry, extra) {
  let point = 0xe000;
  function marker() {
    while (point <= 0xf8ff) {
      const c = String.fromCodePoint(point++);
      if (!text.includes(c)) return c;
    }
    throw new Error("No free fixture markers");
  }
  const close = marker();
  const carriage = marker();
  const encoded = text.replaceAll("}", close).replaceAll("\r", carriage);
  const result = await run([mode, close, carriage, encoded], entry, { ...modules, ...extra });
  if (result.code || result.stderr) throw new Error(JSON.stringify(result));
  return result.stdout.trimEnd().split("\n");
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const text = new TextDecoder("utf8", { fatal: true, ignoreBOM: true }).decode(readFileSync(process.argv[2] ?? 0));
  for (const row of await lex(text, process.argv[3])) console.log(row);
}
