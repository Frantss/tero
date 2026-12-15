# 0005 · One Tero API for RPC and REST

**Status: Draft** · 14 December 2026

[Proposal index](../README.md) · [Architecture](architecture.md) · [Run the experiment](experiment.md) · [Application](prototype/demo.tero) · [Framework](prototype/framework.tero)

## Define the procedures once

Use an ordinary Tero library to define an API, share middleware and expose the same procedures over RPC and REST. Follow [oRPC’s contract-first approach](https://orpc.dev/docs/contract/implementation): describe the contract before serving requests, then bind the implementation in the scope where the store is available.

This is the running example. `api()` builds the typed contracts and indexes their RPC and REST addresses once. If a name or path conflicts, startup fails.

```tero
type Invoices = {
  find: Procedure<Principal, FindInput, Invoice, FindFailure>,
  create: Procedure<Principal, CreateInput, Created, CreateFailure>,
};

fails RouteConflict
fn api() -> Router<Invoices> {
  let secured = group("invoices", authentication());
  let find = secured
    |> procedure(%, "find")
    |> get(%, "/invoices/:id")
    |> input(%, find_input())
    |> output(%, invoice_replies());
  let create = secured
    |> procedure(%, "create")
    |> post(%, "/invoices")
    |> input(%, create_input())
    |> output(%, created_replies());
  return try router(Invoices { find, create }, [find.route, create.route]);
}
```

The two procedures inherit authentication from `secured`. Each has its own input type, result type and set of errors. The group and procedure names form the RPC path. The REST method and path sit next to the input and output mappings.

## Bind the handlers

```tero
needs Store
fn serve(routes: Router<Invoices>, request: Request) -> Reply {
  let invoices = routes.contract;
  return resolve(routes, request)
    |> handle(%, invoices.find, (user, data) => catch Store.find(user.team, data.id))
    |> handle(%, invoices.create, (user, data) => catch Store.create(user.team, data.reference))
    |> finish(%);
}
```

`user` is a `Principal` produced by authentication. `data` is a `FindInput` or `CreateInput`, according to the contract. Replacing the find implementation with the create implementation fails compilation. Neither handler parses a URL or decides whether its caller used RPC.

`serve` runs per request. It reuses the route index and the pure middleware and codecs. The two `handle` steps still compare the selected procedure with the bindings in order. This small amount of repeated work keeps the store calls inside the active capability scope. [Architecture and tradeoffs](architecture.md).

## Two ways to use the same API

An oRPC client can call:

```ts
await client.invoices.create({ reference: "inv_1" })
await client.invoices.find({ id: "inv_1" })
```

An HTTP client can call:

```http
POST /invoices HTTP/1.1
Content-Type: application/json
Authorization: test-user

{"reference":"inv_1"}
```

```http
GET /invoices/inv_1 HTTP/1.1
Authorization: test-user
```

The [experiment](experiment.md) crosses those boundaries: create by RPC and read by REST, then reverse the direction. The same Tero machine holds both invoices. RPC create returns 200, REST create returns 201. Both paths report the same public error codes.

## What the prototype establishes

| oRPC idea | Tero result |
|---|---|
| [Procedure builders](https://orpc.dev/docs/procedure) | Two reusable contracts with different input, output and failure types |
| Shared middleware | One group supplies the typed principal for both procedures |
| [Router organization](https://orpc.dev/docs/router) | One invoice group with two leaves and an index built before dispatch |
| [REST metadata](https://orpc.dev/docs/openapi/routing) | GET and POST bindings on those same procedures |
| [RPC client](https://orpc.dev/docs/rpc/handler) | A real client accepted the tested successes and errors via an in-memory bridge |

The client test uses JavaScript to translate JSON and run a fixed batch in Wasm. A listening server, arbitrary nested routers, inferred client types and OpenAPI export are future work. The framework uses no compiler extension or special input format.

## Decision history

- **14 December 2026 · Draft opened.** Replace an application-wide operation switch with composable procedures.
- **14 December 2026 · Second prototype.** Move contract construction and route validation out of the request path. Retain request-scoped handler binding under Tero’s existing capability rules. Compare the extra declarations against the cost of rebuilding a router on each request before settling the API.
