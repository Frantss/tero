import { unresponsiveFirstWorker } from "../test/timeout.ts";
import { createCompiler, runModule } from "@tero/web";
import type { CompileResult, RunEnd, RunHandle } from "@tero/web";

const source = document.querySelector<HTMLTextAreaElement>("#source")!;
const run = document.querySelector<HTMLButtonElement>("#run")!;
const stop = document.querySelector<HTMLButtonElement>("#stop")!;
const output = document.querySelector<HTMLPreElement>("#output")!;
const compiler = createCompiler();
let active: RunHandle | null = null;

source.value = `from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let count = 3i;
  let name = "Tero";
  Console.print("{name} has {count} users");
  return ExitCode.Success;
}
`;

const project = `from "@tero/build" import { Project };

type Layer =
  | App;

fn project() -> Project<Layer> {
  return Project { name: "hello", layers: [Layer.App], packages: [] };
}
`;

const module = `from "@tero/build" import { Module };
from "project" import { Layer };

fn module() -> Module<Layer> {
  return Module { layer: Layer.App, uses: ["@tero/host"], exports: [] };
}
`;

function describe(end: RunEnd): string {
  switch (end.kind) {
    case "exit": return `exit ${end.code}`;
    case "undecided":
    case "defect": {
      const { rule, site } = end.kind === "defect" ? end.defect : end.undecided;
      const reason = end.kind === "defect" ? end.defect.reason : undefined;
      const location = site ? ` at ${site.path}:${site.line}:${site.column}` : "";
      return `${end.kind} [${rule}]${location}${reason === undefined ? "" : `: ${reason}`}`;
    }
    case "error": return `error: ${end.message}`;
    default: return end.kind;
  }
}

export async function start(program: Uint8Array): Promise<void> {
  run.disabled = true;
  stop.disabled = false;
  output.textContent = "";
  active = runModule(program, (_stream, text) => { output.textContent += text; });
  const end = await active.done;
  output.textContent += describe(end) + "\n";
  active = null;
  run.disabled = false;
  stop.disabled = true;
}

export async function compileTwiceWithLimit(
  slow: Record<string, string>,
  quick: Record<string, string>,
): Promise<[CompileResult, CompileResult]> {
  const limited = unresponsiveFirstWorker();
  try {
    return [await limited.compile(slow), await limited.compile(quick)];
  } finally {
    limited.dispose();
  }
}

export async function compileAndRun(files: Record<string, string>): Promise<number> {
  run.disabled = true;
  output.textContent = "Compiling…";
  try {
    const started = performance.now();
    const result = await compiler.compile(files);
    const elapsed = performance.now() - started;
    if (result.ok) {
      await start(result.module);
    } else {
      output.textContent = result.diagnostics.map((diagnostic) => {
        const place = diagnostic.path && diagnostic.start
          ? `${diagnostic.path}:${diagnostic.start.line}:${diagnostic.start.column}: ` : "";
        return `${place}[${diagnostic.rule ?? diagnostic.kind}] ${diagnostic.message}`;
      }).join("\n");
    }
    return elapsed;
  } catch (error: unknown) {
    output.textContent = error instanceof Error ? error.message : String(error);
    return Number.NaN;
  } finally {
    run.disabled = false;
  }
}

run.addEventListener("click", () => {
  void compileAndRun({ "project.tero": project, "app/mod.tero": module, "app/main.tero": source.value });
});

stop.addEventListener("click", () => active?.stop());
window.addEventListener("pagehide", () => { active?.stop(); compiler.dispose(); });
