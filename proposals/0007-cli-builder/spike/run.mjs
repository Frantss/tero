import { readdirSync, readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(process.env.COMPILER ?? `${here}/../../../../tero-compiler/compiler`);
const load = (name) => import(pathToFileURL(`${root}/web/src/${name}.ts`));
const { compileWith } = await load("wire");
const { runProgram } = await load("host");
const wasm = (name) => new WebAssembly.Module(readFileSync(`${root}/web/dist/tero_${name}.wasm`));
const compiler = new WebAssembly.Instance(wasm("compiler"));
const runtime = wasm("rt");
const read = (name) => readFileSync(`${here}/project/${name}`, "utf8");
const project = { "project.tero": read("project.tero") };
for (const dir of ["cli", "terminal", "app"]) {
  for (const file of readdirSync(`${here}/project/${dir}`).filter(name => name.endsWith(".tero"))) {
    project[`${dir}/${file}`] = read(`${dir}/${file}`);
  }
}

export function literal(arg) {
  if (/[}\u0000-\u0008\u000b-\u001f]/u.test(arg) || !arg.isWellFormed()) {
    throw new Error("The Wasm fixture cannot encode this argument as a Tero string literal");
  }
  return JSON.stringify(arg).replaceAll("{", "\\{");
}

export function compile(argv, source = project["app/main.tero"], extra = {}) {
  const batch = `fn arguments() -> Array<String> {\n  return [${argv.map(literal).join(", ")}];\n}`;
  return compileWith(compiler.exports, {
    ...project,
    ...extra,
    "app/main.tero": source,
    "app/arguments.tero": batch,
  });
}

export async function run(argv, source, extra) {
  const built = compile(argv, source, extra);
  if (!built.ok) {
    throw new Error(built.diagnostics.map(d =>
      `${d.path}:${d.start?.line} [${d.rule}] ${d.message}`).join("\n"));
  }
  const output = { stdout: "", stderr: "" };
  const end = await runProgram({
    program: new WebAssembly.Module(built.module), runtime, fuel: 1000000,
    output: (stream, text) => { output[stream] += text; },
    stop: new AbortController().signal, pause: async () => {},
  });
  if (end.kind !== "exit") throw new Error(JSON.stringify(end));
  return { ...output, code: end.code };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const result = await run(process.argv.slice(2));
  process.stdout.write(result.stdout);
  process.stderr.write(result.stderr);
  process.exitCode = result.code;
}
