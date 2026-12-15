import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { createORPCClient } from "@orpc/client";
import { RPCLink } from "@orpc/client/fetch";

const root = resolve(process.argv[2]);
const load = (name) => import(pathToFileURL(`${root}/web/src/${name}.ts`));
const { compileWith } = await load("wire");
const { runProgram } = await load("host");
const wasm = (name) => new WebAssembly.Module(readFileSync(`${root}/web/dist/tero_${name}.wasm`));
const compiler = new WebAssembly.Instance(wasm("compiler"));
const runtime = wasm("rt");
const project = Object.fromEntries(
  ["project.tero", "app/mod.tero"].map((name) => [name, readFileSync(`${root}/programs/hello/${name}`, "utf8")]),
);
for (const file of ["demo.tero", "framework.tero", "fixture.tero"]) {
  project[`app/${file}`] = readFileSync(new URL(file, import.meta.url), "utf8");
}

function literal(value) {
  assert.match(value, /^[a-zA-Z0-9_/-]*$/);
  return JSON.stringify(value);
}

async function capture(start) {
  const recorded = Promise.withResolvers();
  const fetch = async (request) => {
    const response = Promise.withResolvers();
    recorded.resolve({ request, response });
    return response.promise;
  };
  const result = start(fetch);
  const call = await Promise.race([recorded.promise, result]);
  assert.ok(call?.request, "expected an HTTP request");
  const { request, response } = call;
  const path = new URL(request.url).pathname;
  const rpc = path.startsWith("/rpc/");
  const body = request.method === "POST" ? await request.json() : {};
  const data = rpc ? body.json : body;
  const token = request.headers.get("authorization") ?? "";
  const method = { GET: "Get", POST: "Post" }[request.method];
  assert.ok(method);
  const line = `incoming(Method.${method}, ${literal(path)}, ${literal(token)}, ${literal(data.reference ?? data.id ?? "")})`;
  return { line, path, rpc, method, response, result };
}

const rpc = (call, token = "test-user") => capture((fetch) => {
  const link = new RPCLink({ url: "http://fixture.test/rpc", headers: { authorization: token }, fetch });
  return call(createORPCClient(link).invoices);
});
const rest = (path, reference, token = "test-user") => capture((fetch) => fetch(new Request(`http://fixture.test${path}`, {
  method: reference === undefined ? "GET" : "POST",
  headers: { authorization: token, "content-type": "application/json" },
  body: reference === undefined ? undefined : JSON.stringify({ reference }),
})));

const calls = [
  [await rpc((c) => c.create({ reference: "inv_1" })), 200, { reference: "inv_1" }],
  [await rest("/invoices/inv_1"), 200, { id: "inv_1" }],
  [await rest("/invoices", "inv_2"), 201, { reference: "inv_2" }],
  [await rpc((c) => c.find({ id: "inv_2" })), 200, { id: "inv_2" }],
  [await rpc((c) => c.find({ id: "missing" })), 404, "NOT_FOUND"],
  [await rest("/invoices/missing"), 404, "NOT_FOUND"],
  [await rpc((c) => c.create({ reference: "inv_2" })), 409, "CONFLICT"],
  [await rest("/invoices", "inv_1"), 409, "CONFLICT"],
  [await rpc((c) => c.find({ id: "inv_1" }), ""), 401, "UNAUTHORIZED"],
  [await rest("/invoices/inv_1", undefined, ""), 401, "UNAUTHORIZED"],
  [await rpc((c) => c.create({ reference: "inv_denied" }), ""), 401, "UNAUTHORIZED"],
  [await rest("/invoices", "inv_denied", ""), 401, "UNAUTHORIZED"],
  [await rpc((c) => c.create({ reference: "bad" })), 400, "BAD_REQUEST"],
  [await rest("/invoices", "bad"), 400, "BAD_REQUEST"],
  [await rest("/invoices/a/b"), 404, "NOT_FOUND"],
];

project["app/batch.tero"] = `from "@tero/host" import { Method, Request };
fn batch() -> Array<Request> {
  return [${calls.map(([call]) => call.line).join(",\n")}];
}`;

async function execute(files) {
  const compiled = compileWith(compiler.exports, files);
  if (!compiled.ok) throw new Error(JSON.stringify(compiled.diagnostics));
  let output = "";
  const end = await runProgram({
    program: new WebAssembly.Module(compiled.module),
    runtime,
    fuel: 100000,
    output: (_, text) => { output += text; },
    stop: new AbortController().signal,
    pause: async () => {},
  });
  return { end, output };
}

const { end, output } = await execute(project);
assert.deepEqual(end, { kind: "exit", code: 0 });
const lines = output.trim().split("\n");
assert.equal(lines.pop(), "calls 4 4");
assert.equal(lines.length, calls.length);
for (const [i, [call, expectedStatus, expected]] of calls.entries()) {
  const [status, value] = lines[i].split(" ");
  assert.equal(Number(status), expectedStatus, call.path);
  const create = call.rpc ? call.path.endsWith("/create") : call.method === "Post";
  const data = expectedStatus >= 400
    ? { defined: false, code: value, message: value }
    : create ? { reference: value } : { id: value };
  if (call.rpc && expectedStatus >= 400) {
    const rejected = assert.rejects(call.result, (e) => e.code === expected && e.status === expectedStatus);
    call.response.resolve(Response.json({ json: data }, { status: Number(status) }));
    await rejected;
  } else {
    call.response.resolve(Response.json(call.rpc ? { json: data } : data, { status: Number(status) }));
    const response = await call.result;
    const received = call.rpc ? response : await response.json();
    assert.deepEqual(expectedStatus >= 400 ? received.code : received, expected);
  }
  console.log(call.method, call.path, status, value);
}
console.log("One batch: 4 reads, 4 writes");

const api = project["app/demo.tero"];
for (const [before, after] of [
  ['procedure(%, "create")', 'procedure(%, "find")'],
  ['post(%, "/invoices")', 'get(%, "/invoices/:id")'],
]) {
  const duplicate = await execute({ ...project, "app/demo.tero": api.replace(before, after) });
  assert.deepEqual(duplicate.end, { kind: "exit", code: 1 });
  assert.equal(duplicate.output, "");
}
const wrong = compileWith(compiler.exports, {
  ...project, "app/demo.tero": api.replace("Store.find(user.team, data.id)", "Store.create(user.team, data.id)"),
});
assert.equal(wrong.ok, false);
assert.ok(wrong.diagnostics.some((d) => d.message.includes("Created") || d.message.includes("CreateFailure")));
console.log("Rejected duplicate RPC and REST bindings and mismatched handler");
