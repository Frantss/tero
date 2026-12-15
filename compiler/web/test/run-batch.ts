import { readFileSync, writeFileSync } from "node:fs";
import { runProgram } from "../src/host.ts";

type Job = { id: string; module: string };
type Site = { path: string; line: number; column: number } | null;
type End = { kind: string; code?: number; defect?: { rule: string; site: Site }; undecided?: { rule: string; site: Site }; message?: string };

const [runtimePath, listPath, seconds] = process.argv.slice(2);
const jobs: Job[] = JSON.parse(readFileSync(listPath, "utf8"));
const runtime = new WebAssembly.Module(readFileSync(runtimePath));
const limit = Number(seconds ?? 20) * 1000;

let latestMemory: WebAssembly.Memory | null = null;
const RealMemory = WebAssembly.Memory;
(WebAssembly as { Memory: unknown }).Memory = class extends RealMemory {
  constructor(descriptor: WebAssembly.MemoryDescriptor) {
    super(descriptor);
    latestMemory = this;
  }
};

function place(site: Site): string {
  return site === null ? "" : " " + site.path + ":" + site.line + ":" + site.column;
}

function describe(end: End): string {
  if (end.kind === "exit") return "exit " + end.code;
  if (end.kind === "defect") return "defect " + end.defect!.rule + place(end.defect!.site);
  if (end.kind === "undecided") return "undecided " + end.undecided!.rule + place(end.undecided!.site);
  if (end.kind === "error") return "error " + end.message;
  return end.kind;
}

for (const job of jobs) {
  let stdout = "";
  latestMemory = null;
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), limit);
  const started = performance.now();
  let end: End;
  try {
    end = (await runProgram({
      program: new WebAssembly.Module(readFileSync(job.module)),
      runtime,
      fuel: 100_000,
      stop: stop.signal,
      output: (stream, text) => {
        if (stream === "stdout") stdout += text;
      },
      pause: () => new Promise((resolve) => setTimeout(resolve, 0)),
    })) as End;
  } catch (error) {
    end = { kind: "error", message: String(error).slice(0, 300) };
  }
  clearTimeout(timer);
  const pages = latestMemory === null ? 0 : (latestMemory as WebAssembly.Memory).buffer.byteLength / 65_536;
  writeFileSync(job.module + ".stdout", stdout);
  writeFileSync(job.module + ".end", describe(end) + "\n");
  writeFileSync(job.module + ".stats", Math.round(performance.now() - started) + " " + pages + "\n");
  console.log(job.id);
}
