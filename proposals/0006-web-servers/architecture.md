# Rust implementation, Tero interfaces

[0006 · Web servers](README.md) · [Library guide](libraries.md) · [Tracker tests](tracker.md)

## Do we need FFI?

A Wasm program needs a bridge to the host. **The application author does not need a public foreign function interface to use a Rust-backed library.** Start with operations that a server host knows how to implement. A capability describes the work and a handler selects the implementation. Declaring a capability alone does not link a Rust crate.

```mermaid
flowchart TD
  A[Tracker procedure] --> B[IssueStore capability]
  B --> C[PostgreSQL handler in Tero]
  B --> D[In-memory test handler]
  C --> E[Typed database operations]
  E --> F[Server host adapter]
  F --> G[Rust connection pool and driver]
  G --> H[(PostgreSQL)]
```

`IssueStore` belongs to Tracker. Its operations include creating an issue and finding one by project and number. SQL values and driver errors stay inside the persistence adapter. A test can replace the store to exercise the application, or use a real PostgreSQL instance to exercise transactions. The two tests catch different bugs.

## Three levels of integration

| Level | Use it when | Decision |
|---|---|---|
| Built-in host implementation | A standard operation such as HTTP or secure randomness needs OS access. | Start here. Link Rust crates into the server host. |
| Native package adapter | A specialized package needs a native library and a second integration demonstrates a reusable boundary. | Prototype with a host-owned adapter first. Decide how to declare, build, version and distribute adapters from evidence. |
| Public FFI | Package authors need to bind arbitrary native libraries and the supported adapter model cannot express their requirements. | Require a separate proposal with real callers, ownership rules and a portability story. |

For the first PostgreSQL experiment, a server build can explicitly include the adapter. Record every compiler, linker and host change it takes. Compare the next adapter with the first. If each crate needs compiler knowledge of its own types, the boundary is too specific. A stable package ABI, dynamic loading and raw pointer access are separate decisions.

## What the bridge must preserve

- **Ownership.** The host owns sockets, pools and native buffers. Exchange Tero data or scoped resource identities across the boundary. A transaction must stay on one connection. Define how completion, failure and cancellation return or discard that connection.
- **Scheduling.** A pending database call must leave other requests able to run. A Rust executor can drive I/O. Tero still defines task lifetime and cancellation. Test what happens when a request stops waiting after a write was sent.
- **Failures.** Translate expected errors into declared failures. Distinguish an absent row, a rejected write and an unavailable store. Do not expose driver diagnostics in a public response or retry a write of unknown outcome automatically.
- **Portability.** State which host supplies each operation. A browser build can share contract records and run fakes without a PostgreSQL driver. An unsupported target needs a clear diagnostic rather than a silent substitute.
- **Cost.** Measure copies, allocation, queueing and cancellation under load. Keep the useful operation coarse enough to avoid crossing the host boundary for every field or byte.

## Reference checkpoints

| Reference | Consequence for the first experiments |
|---|---|
| [Host interface](../../spec/reference/16-host-interface.md) · `[host.entry.server]`, `[host.entry.requests]`, `[host.defect.request]` | Install handlers in `main`, call `Http.serve` there and isolate request defects. Verify a second request can finish. `[host.defect.response]` is Open, so do not assert a particular defect response. |
| [Capabilities](../../spec/reference/11-capabilities-and-handlers.md) · `[capabilities.lambda.escape]` | Keep effectful callbacks in scope. Do not hide retained Tero callbacks inside a native registry. |
| [Standard modules](../../spec/reference/19-standard-modules.md) · `[host.http.operations]`, `[host.http.headers]`, `[json.codec]` | Check actual host and codec support. Preserve repeated headers such as `Set-Cookie`. A Rust JSON parser does not define how Tero records and variants map to JSON. |
| Same chapter · `[host.bytes.type]`, `[host.net.purpose]`, `[host.random.native]` | HTTP bodies are text in the provisional design. Start with presigned object uploads. Evaluate binary bodies and streaming separately. A Tero protocol driver remains possible; it need not precede a working database client. |
| [Modules](../../spec/reference/04-modules-and-projects.md) · `[modules.path.standard]`, `[modules.path.package]` | Official maintenance and standard-module status are different decisions. Keep specialized libraries outside the standard namespace by default. |

The server host should enforce limits before buffering request bodies. A Tero handler that receives a complete string is already too late to bound that allocation. The same boundary matters for webhook signatures that require the exact original bytes.
