import { $ } from "bun";
import { cp, mkdir, readdir, rm } from "node:fs/promises";
import { join } from "node:path";

const web = join(import.meta.dir, "..");
const repository = join(web, "../..");
const distribution = join(web, "dist");
const generatedCompiler = join(web, "src/compiler");
const wasmFile = join(repository, "target/wasm32-unknown-unknown/release/tero_playground.wasm");

await $`cargo build -p tero-playground --release --target wasm32-unknown-unknown`.cwd(repository);
await rm(generatedCompiler, { recursive: true, force: true });
await $`wasm-bindgen ${wasmFile} --target web --no-typescript --out-dir ${generatedCompiler}`;

await rm(distribution, { recursive: true, force: true });
await mkdir(distribution, { recursive: true });

const result = await Bun.build({
  entrypoints: [join(web, "src/main.js"), join(web, "src/compiler-worker.js"), join(web, "src/run-worker.js")],
  outdir: distribution,
  minify: true,
});
if (!result.success) {
  for (const message of result.logs) console.error(message);
  process.exit(1);
}

await cp(join(generatedCompiler, "tero_playground_bg.wasm"), join(distribution, "tero.wasm"));
await cp(join(web, "src/index.html"), join(distribution, "index.html"));
await cp(join(web, "src/style.css"), join(distribution, "style.css"));
await Bun.write(join(distribution, "examples.json"), JSON.stringify(await readExamples()));

async function readExamples() {
  const directory = join(repository, "examples");
  const names = (await readdir(directory)).filter((name) => name.endsWith(".tero")).sort();
  return Promise.all(
    names.map(async (name) => ({
      name: name.replace(/\.tero$/, ""),
      source: await Bun.file(join(directory, name)).text(),
    })),
  );
}