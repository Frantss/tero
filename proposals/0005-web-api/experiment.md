# Reusable router experiment

[0005 · RPC and REST](README.md) · [Application](prototype/demo.tero) · [Framework](prototype/framework.tero) · [Recording store](prototype/fixture.tero) · [Test bridge](prototype/trial.mjs)

## What ran

The trial used `@orpc/client` 1.17.3, Node 26.13.1 and the existing Tero Wasm compiler and runtime in the `tero-compiler` worktree at `26b3f88`. One positive batch ran **15 requests with one router and one store**. Two independent startup failure cases and a compile-time type check ran separately.

| Scenario | RPC | REST |
|---|---|---|
| Create `inv_1` through RPC, read it through REST | 200 created | 200 found |
| Create `inv_2` through REST, read it through RPC | 200 found | 201 created |
| Read a missing invoice | 404 `NOT_FOUND` | 404 `NOT_FOUND` |
| Create a duplicate | 409 `CONFLICT` | 409 `CONFLICT` |
| Unauthenticated read and create | 401 each | 401 each |
| Invalid create reference | 400 `BAD_REQUEST` | 400 `BAD_REQUEST` |
| Extra path segment `/invoices/a/b` | — | 404 `NOT_FOUND` |

The table machine recorded four reads and four attempts to write, including the two conflicts. These totals account for the successful and missing lookups and the successful and duplicate creates. Rejected requests added no calls. The returned IDs came from the store handler. A fixed credential gives team `north`, which scopes the machine’s keys.

The test mutates the fixture in memory for three negative cases. Registering the same RPC name twice or the same REST pattern twice returned the startup failure exit code before any request output. Binding `Store.create` to `invoices.find` failed compilation. The compiler checked the types; the library checked the route keys.

## Test boundary

`RPCLink` constructs the actual RPC requests. The bridge intercepts `fetch` and prepares a batch of fixture values, including REST `Request` objects. It extracts a single scalar from the JSON input, supplies it as the Tero request body and compiles the fixed batch in a virtual project. Tero executes the requests sequentially. The bridge formats status and scalar output as REST JSON or oRPC envelopes, then delivers each response to its caller. The RPC client parses success values and errors.

Both read IDs are known to the fixture in advance. The second request was not created dynamically from the first response. The batch proves shared state, dispatch and client decoding. It does not test concurrent calls, wire parsing in Tero, a socket, persistent deployment or the full oRPC protocol. The bridge is a test harness, not a way to run untrusted application requests.

## Reproduce

From this proposal directory, set `COMPILER` to the absolute path of the compiler worktree’s `compiler/` folder. It needs `web/dist/tero_compiler.wasm`, `web/dist/tero_rt.wasm` and the `programs/hello` project files. Use a scratch directory for the test dependency.

```sh
work=$(mktemp -d)
cp prototype/*.tero prototype/trial.mjs "$work/"
(
  cd "$work" &&
  npm install --ignore-scripts --no-audit --no-fund @orpc/client@1.17.3 &&
  node trial.mjs "$COMPILER"
)
```

## Next tests

1. Detect missing and duplicate handler bindings independently of route collisions. Benchmark handler selection as the number of procedures grows.
2. Add resource-level middleware after input validation. Prove an incompatible context fails at the binding and a refused call never reaches the store.
3. Replace the scalar fixture with real request and response codecs. Exercise malformed JSON, optional inputs, repeated parameters, typed errors and invalid output.
4. Test a listening host and the oRPC client without a JSON bridge. Validate documentation against the actual wire results before claiming OpenAPI support.

## Earlier REST segment experiment
The existing Wasm compiler and runtime in the `tero-compiler` worktree (`feat/compiler` at `26b3f88`) compiled and ran a routing test. It constructed `@tero/host` request values in memory. No socket, HTTP listener, JSON library or database was used.

The example below is the entire test source. It uses the `project.tero` and `app/mod.tero` from `compiler/programs/hello`. Substitute it for `app/main.tero` in a virtual project. Compile with `compileWith` from `compiler/web/src/wire.ts` using the compiler Wasm module, then pass the program and runtime modules to `runProgram` in `compiler/web/src/host.ts`.

```tero
from "@tero/host" import { Console, Method, Request, native_console };

type Route =
  | Show { id: String }
  | Create
  | Missing
  | WrongMethod { allow: String };

fn route(request: Request) -> Route {
  let path = match Array.first(String.split(request.url, "?")) {
    Option.Some { value } => value,
    Option.None => "",
  };
  return match String.split(path, "/") {
    ["", "invoices"] => match request.method == Method.Post {
      true => Route.Create,
      false => Route.WrongMethod { allow: "POST" },
    },
    ["", "invoices", id] when id != "" => match request.method == Method.Get {
      true => Route.Show { id },
      false => Route.WrongMethod { allow: "GET" },
    },
    _ => Route.Missing,
  };
}

fn describe(method: Method, url: String) -> String {
  let request = Request { method, url, headers: [], body: "" };
  return match route(request) {
    Route.Show { id } => "show {id}",
    Route.Create => "create",
    Route.Missing => "404",
    Route.WrongMethod { allow } => "405 {allow}",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(describe(Method.Get, "/invoices/inv_1?expand=items"));
  Console.print(describe(Method.Post, "/invoices"));
  Console.print(describe(Method.Get, "/invoices/"));
  Console.print(describe(Method.Get, "/invoices/a/b"));
  Console.print(describe(Method.Delete, "/invoices/inv_1"));
  Console.print(describe(Method.Get, "/invoices"));
  return ExitCode.Success;
}
```

Observed output, exit code 0:

```text
show inv_1
create
404
404
405 GET
405 POST
```

The output strings represent routing decisions. The test does not construct real 405 responses or set headers. The test sum includes rejections in `Route` to keep the fixture small. This isolated test predates the builder. It is not part of the application API.

Two controls matter:

1. A separate run matched the literal path `/invoices/a/b` against the string template `/invoices/{id}`. It printed `a/b`. The segment matcher above rejected the same input. This is the difference between text matching and routing, not a compiler bug.
2. Removing the `Route.Create` arm from `describe` produced `[matching.coverage.complete]` at `app/main.tero:29:10`: ``no arm matches `Route.Create` ``. This is the completeness check a route table of stored callbacks would lose.
