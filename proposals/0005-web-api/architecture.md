# Reusable contracts and request-scoped handlers

[0005 · RPC and REST](README.md) · [Framework source](prototype/framework.tero) · [Test results](experiment.md)

## What gets built once

The application constructs a named `Invoices` record. Its fields have different types. The framework’s generic `Router<T>` keeps this record alongside a map of string addresses to ordinary `Route` data. The map never needs a dynamic value type or an effectful closure.

| Step in `api()` | Type for the lookup procedure |
|---|---|
| `group("invoices", authentication())` | `Group<Principal>` |
| `procedure(%, "find")` | `Candidate<Principal>` |
| `get(%, "/invoices/:id")` | `Binding<Principal>` |
| `input(%, find_input())` | `Input<Principal, FindInput>` |
| `output(%, invoice_replies())` | `Procedure<Principal, FindInput, Invoice, FindFailure>` |

The create procedure instead accepts `CreateInput`, produces `Created` and can report `CreateFailure`. Both reuse the same middleware definition. The values stored in `Middleware`, `Decoder` and `Replies` are pure functions written directly in records. The group attaches the middleware; it does not authenticate anyone at startup.

`router` validates the route list before accepting requests. The example has four keys:

| Key | Procedure | Success |
|---|---|---|
| `POST /rpc/invoices/find` | `invoices.find` | 200 |
| `GET /invoices/:id` | `invoices.find` | 200 |
| `POST /rpc/invoices/create` | `invoices.create` | 200 |
| `POST /invoices` | `invoices.create` | 201 |

An unsupported REST shape or a repeated key fails registration. A procedure’s RPC path identifies it after lookup. This implementation supports one group level and the two REST shapes above. It does not implement a general path matcher.

## What happens on each request

1. `resolve` removes the query string, matches the method and path shape and looks up a normalized key. A match carries the selected procedure, success status and raw input. An unknown path becomes a finished 404.
2. Each `handle` checks the selected identity. Only the matching binding runs the middleware and decoder. No handler runs after a finished reply.
3. Successful authentication gives a typed `Principal`. Missing credentials give 401. A rejected input gives 400. The demo uses a test credential and narrow scalar decoders. A production policy must verify credentials independently of client data.
4. The callback can use `Store` because `serve` explicitly lists it. The callback calls the operation with `catch`, so the framework sees a typed `Result<O,E>`. The procedure’s pure reply functions convert that value to success data or a specific error.
5. The bridge serializes the response. A registered route that reached `finish` without a binding produces `UNIMPLEMENTED`. Treat that as a wiring defect in the application.

`[capabilities.lambda.escape]` forbids storing a function that uses a capability. `[capabilities.lambda.escape_check]` also restricts storing a function parameter. `[expressions.function.effects]` assigns the store dependency to the function that writes the callback, and `[failures.lambda.no_fail]` requires a non-failing callback. This is why `api` can run without `Store` while `serve` cannot.

## Where the design still costs too much

The first prototype rebuilt the route chain for each request. This version indexes paths once, **but the number of handler comparisons still grows with the number of bindings**. No latency or memory improvement has been measured. Copy costs for generic router values also need measurement.

The author lists the procedures in the contract record, the route list and the handler chain. The checker verifies types but cannot prove a field was registered and handled exactly once. In particular, a missing binding and a duplicate binding are different from duplicate paths. Test both before promising registration completeness.

The next comparison should keep `invoices.find` and `invoices.create` discoverable while reducing this repetition. Explore a typed group that owns its route list and selects a smaller binder by group. Measure empty matches, first and last hits, and allocated bytes at increasing route counts. Reject designs that store effectful callbacks or introduce a second application-wide switch.

## Transport and middleware

- Form RPC paths from group and leaf names. Keep the mounted RPC prefix separate from REST route patterns. A failed RPC call must not fall through to REST.
- Bind REST method, path, input locations and success status at the procedure. Reject duplicate routes, ambiguous path shapes and duplicate RPC names before listening in the full design. Test `/invoices/recent` against `/invoices/:id` in either declaration order.
- Split the query from the path and split literal path separators before decoding each segment once. Reject malformed escapes, empty IDs and decoded separators. A wrong method on a known REST path should give 405 with `Allow`. The demo handles a subset of paths. It returns 404 rather than 405 for a wrong method.
- Keep request credentials separate from client input. An unauthenticated request must not reach the store. Add resource-level middleware after validation for checks that require a typed ID. Require a recording fake to verify exactly one store call on success and none after rejection.
- Represent input validation as a fallible decoder in the full library. Response validation and serialization are separate decisions. A typed `Invoice` alone does not validate untrusted JSON.
- Follow the [oRPC wire protocol](https://orpc.dev/docs/rpc/protocol) for supported RPC values. An RPC success wraps data in `json`; REST returns the public body directly. Keep error codes stable and hide storage diagnostics. Test declared errors, unsupported serializer metadata and malformed envelopes separately.
- Translate a typed `Result` at the boundary rather than encoding it directly under `[json.codec]`. Keep transport failures separate from HTTP status responses under `[host.http.status]`. Host defects follow `[host.defect.request]`; `[host.defect.response]` remains Open.

## Host and client boundaries

Install the store and HTTP handlers in `main`. Call `Http.serve` there under [host.entry.server] and provisional [host.entry.server_main]. The request callback inherits those handlers under [host.entry.requests]. Match startup failure separately. The serving adapter must turn every ordinary procedure result into a response before the callback returns.

Keep the contract independent of the store. A future Tero client can use a typed wrapper over `Http.send`. The JavaScript fixture tests an existing oRPC client’s runtime behavior only. It does not produce TypeScript types from Tero. An optional OpenAPI exporter needs explicit schemas, parameter locations, status codes and error metadata; a path and a function alone are insufficient.
