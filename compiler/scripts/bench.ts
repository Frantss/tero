import { appendFileSync, existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { compilerRoot, leavesOf, loadManifest, repoRoot } from "./categories.ts";

type Row = { workload: string; size: string; milliseconds: string; pages: string };
type Scaling = { name: string; category: string; sizes: number[] };

const grown = [10_000, 100_000, 1_000_000];
const scaling: Scaling[] = [
  { name: "Int sum", category: "numbers-text.int", sizes: grown },
  { name: "Array<Int> append", category: "collections-strings.arrays", sizes: grown },
  { name: "Array.map Int to Int", category: "collections-strings.arrays", sizes: grown },
  { name: "Array.filter Int", category: "collections-strings.arrays", sizes: grown },
  { name: "Array.map Int to record", category: "collections-strings.arrays", sizes: grown },
  { name: "Array.sort Int", category: "collections-strings.arrays", sizes: [10_000, 100_000, 1_000_000] },
  { name: "Array<Point> append", category: "collections-strings.arrays", sizes: grown },
  { name: "string by interpolation", category: "collections-strings.strings", sizes: grown },
  { name: "Map<Int, Int> insert", category: "collections-strings.maps-sets", sizes: grown },
  { name: "record fold", category: "ownership-reuse.reuse-tiers", sizes: grown },
  { name: "record of Array<String> with history", category: "ownership-reuse.reuse-tiers", sizes: grown },
  { name: "G<String> list", category: "ownership-reuse.frames.addresses", sizes: grown },
  { name: "list with the recursive field first", category: "ownership-reuse.frames.addresses", sizes: grown },
  { name: "tree", category: "ownership-reuse.frames.addresses", sizes: grown },
  { name: "deep list copy", category: "ownership-reuse.frames.addresses", sizes: grown },
  { name: "deep list equality", category: "ownership-reuse.frames.addresses", sizes: grown },
  { name: "suspension sum", category: "tasks-clock.suspension", sizes: [1_000, 10_000, 100_000] },
  { name: "timers", category: "tasks-clock.clock", sizes: [1_000, 10_000, 100_000] },
  { name: "tasks", category: "tasks-clock.tasks", sizes: [1_000, 5_000, 10_000] },
  { name: "machines", category: "machines", sizes: [1_000, 10_000, 100_000] },
];

const groups: { category: string; label: string }[] = [
  { category: "programs", label: "compile time of the sample programs and module sizes" },
  { category: "lexer-parser.robustness", label: "compile time of a 2 MB source" },
  { category: "web-host.emitter", label: "module and runtime sizes" },
  ...scaling.map((entry) => ({ category: entry.category, label: entry.name })),
];

function run(command: string[], cwd = compilerRoot): string {
  const result = Bun.spawnSync(command, { cwd, stdout: "pipe", stderr: "inherit", env: { ...process.env, CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? "4" } });
  if (result.exitCode !== 0) throw new Error(command.join(" ") + " failed");
  return result.stdout.toString();
}

function selected(category: string, wanted: string[]): boolean {
  return wanted.length === 0 || wanted.some((name) => category === name || category.startsWith(name + ".") || name.startsWith(category + "."));
}

function largeSource(bytes: number): string {
  const lines = ['from "@tero/host" import { Console, native_console };\n'];
  let size = lines[0].length;
  for (let index = 0; size < bytes; index++) {
    const line = "fn step_" + index + "(value: Int) -> Int {\n  return value + " + (index % 1000) + "i;\n}\n\n";
    lines.push(line);
    size += line.length;
  }
  lines.push('fn main() -> ExitCode {\n  with native_console();\n  let total = step_7(step_3(1i));\n  Console.print("{total}");\n  return ExitCode.Success;\n}\n');
  return lines.join("");
}

function scalingRows(entry: Scaling): Row[] {
  const output = run(["cargo", "run", "-q", "--release", "-p", "tero_wasm", "--example", "scaling", "--", "--tsv", "--sizes", entry.sizes.join(","), entry.name]);
  const rows: Row[] = [];
  for (const line of output.split("\n").filter((text) => text.length > 0)) {
    const [workload, size, milliseconds, pages, verdict] = line.split("\t");
    if (verdict !== "ok") throw new Error(workload + " at " + size + " gave a wrong result");
    rows.push({ workload, size, milliseconds, pages });
  }
  return rows;
}

function compileRows(wanted: string[]): Row[] {
  const rows: Row[] = [];
  if (selected("programs", wanted)) {
    const programs = readdirSync(join(compilerRoot, "programs")).sort().map((name) => join(compilerRoot, "programs", name));
    for (const line of run(["cargo", "run", "-q", "--release", "-p", "tero_web", "--example", "compile_time", "--", ...programs]).split("\n")) {
      if (line.length === 0) continue;
      const [name, sourceBytes, milliseconds, moduleBytes] = line.split("\t");
      rows.push({ workload: "compile " + name, size: sourceBytes, milliseconds, pages: "" });
      rows.push({ workload: "module bytes " + name, size: moduleBytes, milliseconds: "", pages: "" });
    }
  }
  if (selected("lexer-parser.robustness", wanted)) {
    const folder = join(tmpdir(), "tero-bench-large");
    mkdirSync(join(folder, "large/app"), { recursive: true });
    const hello = join(compilerRoot, "programs/hello");
    writeFileSync(join(folder, "large/project.tero"), readFileSync(join(hello, "project.tero")));
    writeFileSync(join(folder, "large/app/mod.tero"), readFileSync(join(hello, "app/mod.tero")));
    writeFileSync(join(folder, "large/app/main.tero"), largeSource(2 * 1024 * 1024));
    const line = run(["cargo", "run", "-q", "--release", "-p", "tero_web", "--example", "compile_time", "--", join(folder, "large")]).trim();
    const [, sourceBytes, milliseconds] = line.split("\t");
    rows.push({ workload: "compile 2 MB source", size: sourceBytes, milliseconds, pages: "" });
  }
  if (selected("web-host.emitter", wanted)) {
    run(["cargo", "build", "-q", "--profile", "web", "--target", "wasm32-unknown-unknown", "-p", "tero_web", "-p", "tero_rt"]);
    for (const name of ["tero_web", "tero_rt"]) {
      const bytes = statSync(join(compilerRoot, "target/wasm32-unknown-unknown/web", name + ".wasm")).size;
      rows.push({ workload: "wasm bytes " + name, size: String(bytes), milliseconds: "", pages: "" });
    }
  }
  return rows;
}

function main(): number {
  const wanted = process.argv.slice(2);
  const known = [...new Set(groups.map((group) => group.category))];
  const leaves = leavesOf(loadManifest());
  for (const category of known) {
    if (!leaves.some((leaf) => leaf === category || leaf.startsWith(category + "."))) throw new Error("benchmark category " + category + " is not a category in categories.toml");
  }
  for (const name of wanted) {
    if (!known.some((category) => category === name || category.startsWith(name + ".") || name.startsWith(category + "."))) {
      console.error("no benchmark in category " + name + "; categories: " + known.sort().join(", "));
      return 2;
    }
  }
  const dirty = Bun.spawnSync(["git", "status", "--porcelain", "--", "compiler"], { cwd: repoRoot, stdout: "pipe" }).stdout.toString().trim();
  if (dirty.length > 0 && !process.env.TERO_BENCH_DIRTY) {
    console.error("measurements come from committed code: commit or stash first (TERO_BENCH_DIRTY=1 overrides)\n" + dirty);
    return 1;
  }
  const commit = Bun.spawnSync(["git", "rev-parse", "--short", "HEAD"], { cwd: repoRoot, stdout: "pipe" }).stdout.toString().trim();
  const date = new Date().toISOString().slice(0, 10);
  run(["cargo", "build", "-q", "--release", "-p", "tero_wasm", "--example", "scaling", "-p", "tero_web", "--example", "compile_time"]);
  const rows: Row[] = [];
  for (const entry of scaling) {
    if (!selected(entry.category, wanted)) continue;
    rows.push(...scalingRows(entry));
  }
  rows.push(...compileRows(wanted));
  const history = join(compilerRoot, "bench/history.tsv");
  mkdirSync(join(compilerRoot, "bench"), { recursive: true });
  if (!existsSync(history)) writeFileSync(history, "commit\tdate\tworkload\tsize\tmedian_ms\tpeak_pages\n");
  for (const row of rows) {
    const line = [commit, date, row.workload, row.size, row.milliseconds, row.pages].join("\t");
    appendFileSync(history, line + "\n");
    console.log(line);
  }
  return 0;
}

process.exit(main());
