import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { literal, run } from "../../0007-cli-builder/spike/run.mjs";

const read = path => readFileSync(new URL(path, import.meta.url), "utf8");
const main = read("main.tero");
const files = {
  "app/mod.tero": read("mod.tero"),
  "app/output.tero": read("output.tero"),
  "config/mod.tero": read("config/mod.tero"),
  "config/schema.tero": read("config/schema.tero"),
  "config/resolve.tero": read("config/resolve.tero"),
};

function data(schema, inputs) {
  const source = schema === undefined ? "Option.None" : `Option.Some { value: ${literal(schema)} }`;
  let values = "Option.None";
  if (inputs) {
    const entries = inputs.vars.map(([key, value]) =>
      `Entry { key: ${literal(key)}, value: ${literal(value)} }`);
    const vars = entries.length ? `Map.from_array([${entries.join(",")}])` : "Map.empty<String, String>()";
    values = `Option.Some { value: Inputs { file: ${literal(inputs.file)}, vars: ${vars} } }`;
  }
  return `fn schema_source() -> Option<String> { return ${source}; }
fn inputs() -> Option<Inputs> { return ${values}; }`;
}

function present(result) {
  const { stdout } = result;
  if (stdout.startsWith('["report",')) {
    const [, version, ok, rows] = JSON.parse(stdout);
    const items = rows.map(row => Object.fromEntries(row));
    return { ...result, stdout: JSON.stringify({ version, ok, items }, null, 2) + "\n" };
  }
  if (stdout.startsWith('["error",')) {
    const [, version, source, line, code] = JSON.parse(stdout);
    const error = { source, line, code };
    return { ...result, stdout: JSON.stringify({ version, ok: false, error }, null, 2) + "\n" };
  }
  return result;
}

const normalize = text => text.replaceAll("\r\n", "\n");

export async function invoke(argv, {
  readSchema = path => path === null ? read("../fixtures/.env.schema") : readFileSync(path, "utf8"),
  readValues = path => readFileSync(path, "utf8"),
  lookup = () => undefined,
} = {}) {
  const pass = (schema, inputs) => run(argv, main, { ...files, "app/data.tero": data(schema, inputs) });
  let result = await pass();
  if (result.code !== 70) return result;
  const schema = normalize(readSchema(JSON.parse(result.stdout)));
  result = await pass(schema);
  if (result.code !== 71) return present(result);
  const [path, ...keys] = result.stdout.trimEnd().split("\n");
  const file = path === "null" ? "" : normalize(readValues(JSON.parse(path)));
  const vars = keys.map(key => [key, lookup(key)]).filter(([, value]) => value !== undefined);
  return present(await pass(schema, { file, vars }));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  let overrides;
  try {
    const result = await invoke(process.argv.slice(2), {
      lookup(key) {
        overrides ??= JSON.parse(process.env.SPIKE_ENV ?? "{}");
        if (!Object.hasOwn(overrides, key)) return undefined;
        const value = overrides[key];
        if (typeof value !== "string") throw new Error("Expected a string override");
        return value;
      },
    });
    process.stdout.write(result.stdout);
    process.stderr.write(result.stderr);
    process.exitCode = result.code;
  } catch {
    process.stderr.write("Fixture input or compilation failed. Check file paths, SPIKE_ENV and supported literals.\n");
    process.exitCode = 1;
  }
}
