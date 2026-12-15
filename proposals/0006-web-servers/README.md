# 0006 · Web servers as Tero’s first real-world workload

**Status: Draft** · 14 December 2026

[Proposal index](../README.md) · [Rust and Tero boundaries](architecture.md) · [Library guide](libraries.md) · [Tracker milestones and tests](tracker.md)

## Decision requested

Use building and operating a web server as the first long-term test of Tero as a general-purpose language. Grow one application, **Tracker**, alongside the compiler, runtime and libraries. Use the next working feature of that application to choose what to build.

**Explicit configuration, enforced consistency.** An agent can maintain configuration. Give it one authoritative declaration for each decision and checks that catch inconsistent changes. Test a recommended combination of libraries together, while letting each project define its own structure. Use [Rails as an example of ecosystem cohesion](rails.md). Judge the stack by how well its libraries work together across a complete feature.

This sets a direction without assigning a release number, deadline or list of mandatory packages. A milestone can expose a language problem, a missing host operation or simply an awkward library. Record which one it is before changing the language.

## The first useful result

Start a Tero process, create an issue with an HTTP client, then retrieve it from a second client. For this first run, use one project and keep the issues in memory.

```http
POST /projects/TER/issues HTTP/1.1
Content-Type: application/json

{"title":"Report a duplicate route at startup"}
```

```http
HTTP/1.1 201 Created
Content-Type: application/json
Location: /projects/TER/issues/1

{"project":"TER","number":1,"title":"Report a duplicate route at startup","state":"open"}
```

The second client follows `Location`. The test must use the number the server assigned. Send a malformed request between the write and read, then check that the issue is still there. These are proposed fixtures, not results from a running server.

[0005’s prototype](../0005-web-api/experiment.md) already tests RPC and REST against one Tero store. Its JavaScript bridge extracts input fields and serializes replies for a fixed Wasm batch. The next experiment should accept requests that were unknown when the program was compiled and return responses over a real socket. That is more useful now than another round of procedure builder design.

## How to choose the next work

1. **Start with a user action.** A second process needs to see an issue after restart. That calls for persistence before it calls for an ORM or checked SQL.
2. **Reuse Rust for mature infrastructure.** Start with a server host and small typed adapters. Keep protocols, cryptographic primitives and native resources behind Tero interfaces.
3. **Design the application-facing libraries in Tero.** Try the APIs with real handlers and fakes. Take ideas from oRPC, Hono, Better Auth and other established libraries where they fit Tero’s capabilities and failures.
4. **Keep the application usable after each step.** Run the old scenarios when adding a new one. Promote a helper into a shared package when another use demonstrates what belongs in its public interface.

Tracker complements the [small examples](../../examples/README.md). Keep the invoice API for precise decimal and validation cases, and the smaller programs for focused language checks. Tracker asks whether those features still work together across module boundaries, restarts, concurrent requests and dependency failures.

## Scope and dependencies

| Proposal | How Tracker uses it |
|---|---|
| [0001 · Observability](../0001-runtime-observability/README.md) | Follow one request through a handler, a database wait and a background job. Begin with useful logs. |
| [0002 · Project-aware extensions](../0002-checked-literals/README.md) | Consider only where an external project input changes a checked interface. Ordinary web libraries have no such dependency. |
| [0003 · Typed SQL](../0003-typed-sql/README.md) | Compare checked queries with the working PostgreSQL adapter once the schema changes in real use. |
| [0004 · Components](../0004-declarative-components/README.md) | A possible first-party client once the server is useful to independent clients. |
| [0005 · Web framework](../0005-web-api/README.md) | Serve shared procedures through REST and RPC. Measure the authoring cost as the application grows. |

The [Reference](../../spec/README.md) decides language behavior. This proposal does not approve a public FFI, a new standard module, a particular Rust dependency or a change to the host contract. The [architecture](architecture.md) identifies where those decisions may arise.

## Decision history

- **14 December 2026 · Draft opened.** Propose web servers as the first sustained workload, Rust-backed infrastructure and Tracker as the integration application. Start with a listening server and an in-memory issue store.
- **15 December 2026 · Rails study.** Evaluate a maintained API starter and route helpers against Tracker before adding generators or new language rules.
- **15 December 2026 · Agent-first correction.** Reject convention over configuration and prescribed web directory layouts. Use the project’s declared module graph and typed application configuration to guide and check edits.
- **15 December 2026 · Scope of the Rails comparison.** Use Rails as a benchmark for ecosystem integration only. Evaluate library designs and implementations independently.
