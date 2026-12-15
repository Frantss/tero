# Library guide

[0006 · Web servers](README.md) · [Host boundary](architecture.md) · [Tracker milestones](tracker.md)

## Which parts can Rust supply?

These are candidates to evaluate when a workload needs them. Alternatives in a row are choices, not a dependency list. Check license, maintenance, supported targets, build size, cancellation and error mapping before adopting a crate. Prefer an existing host implementation when it already meets the contract.

| Need | Rust candidates | What Tero still owns |
|---|---|---|
| Concurrent HTTP server | [Tokio](https://docs.rs/tokio/), [Hyper](https://docs.rs/hyper/), [rustls](https://docs.rs/rustls/) | Server entry, task lifetime, request limits, failures and defect isolation |
| Outbound HTTPS | [Reqwest](https://docs.rs/reqwest/), [url](https://docs.rs/url/) | Explicit deadlines, redirect policy, status handling and fake responses |
| Data formats | [serde_json](https://docs.rs/serde_json/), [base64](https://docs.rs/base64/), [uuid](https://docs.rs/uuid/), [Jiff](https://docs.rs/jiff/) | Typed codecs, missing versus null, numeric precision, field paths and time semantics |
| PostgreSQL | [tokio-postgres](https://docs.rs/tokio-postgres/) with [deadpool-postgres](https://docs.rs/deadpool-postgres/), or [SQLx](https://docs.rs/sqlx/) | Parameter binding, row decoding, transaction scopes, pool limits, migrations and public failures |
| Credentials and cookies | [argon2](https://docs.rs/argon2/), [getrandom](https://docs.rs/getrandom/), [cookie](https://docs.rs/cookie/), [hmac](https://docs.rs/hmac/) | Session creation, rotation, expiration, revocation, cookie policy and CSRF defenses |
| Federated identity | [openidconnect](https://docs.rs/openidconnect/), [oauth2](https://docs.rs/oauth2/), [webauthn-rs](https://docs.rs/webauthn-rs/) | Account linking, recovery, provider configuration and user consent |
| Object storage | [aws-sdk-s3](https://docs.rs/aws-sdk-s3/) or [object_store](https://docs.rs/object_store/), [aws-sigv4](https://docs.rs/aws-sigv4/) for signing | Object keys, authorization, expiration and a replaceable storage interface |
| Mail and jobs | [lettre](https://docs.rs/lettre/) for SMTP, [croner](https://docs.rs/croner/) for schedules | Templates, provider API calls, durable work, retry policy and delivery records |
| Large bodies and live updates | [multer](https://docs.rs/multer/), [async-compression](https://docs.rs/async-compression/), [tokio-tungstenite](https://docs.rs/tokio-tungstenite/) | Upload limits, backpressure, cancellation and connection lifetime |
| Operations | [tracing](https://docs.rs/tracing/), [opentelemetry](https://docs.rs/opentelemetry/), [metrics](https://docs.rs/metrics/) | Stable operation names, request correlation, redaction and the events in 0001 |

Start PostgreSQL with the same parameterized lookup and transactional insert on both candidate stacks. Compare cancellation during a query, pool recovery after rollback, exact decimal round trips and the amount of host glue. `reylo-engine` in [0003](../0003-typed-sql/README.md) analyzes SQL. It does not execute it.

For storage, verify presigned PUT and GET against the intended S3-compatible service before choosing a client. A URL signer may be sufficient for the first attachment. For provider APIs such as Resend or Stripe, try a Tero HTTP client first. Add a native SDK when signing, protocol complexity or maintenance makes that worthwhile.

## Which APIs should we design in Tero?

| Library | Study | Borrow for Tracker |
|---|---|---|
| Web | [oRPC](https://orpc.dev/docs/procedure), [Hono](https://hono.dev/docs/), [Axum](https://docs.rs/axum/) | One typed procedure with RPC and REST bindings, small middleware functions, route groups and direct request tests |
| HTTP helpers | [Hono cookies](https://hono.dev/docs/helpers/cookie), [Hono CORS](https://hono.dev/docs/middleware/builtin/cors) | Cookie utilities that work without the router. Make cross-origin access an explicit policy, including preflight, credentials and `Vary: Origin`. |
| Validation | [Zod](https://zod.dev/), [Valibot](https://valibot.dev/) | Compose checks, report field paths and stable codes. Construct validated domain values only after decoding. |
| Authentication | [Better Auth](https://www.better-auth.com/docs/introduction) | A reusable session core, storage adapters and opt-in account features. Start with email and password. Add organizations when invitations need them. |
| Authorization | [Laravel policies](https://laravel.com/docs/authorization) | Pass a verified principal and resource into explicit policy functions. Keep workspace membership separate from proof of identity. |
| Queries and migrations | [sqlc](https://sqlc.dev/), [Drizzle](https://orm.drizzle.team/), [Atlas](https://atlasgo.io/) | Parameterized queries, readable result types and reviewable schema changes. Make the ordinary client useful before adding analysis. |
| Storage | [Laravel Filesystem](https://laravel.com/docs/filesystem), [OpenDAL](https://opendal.apache.org/) | The same application-facing operations for a fake and an object store. Expose provider-specific features only when a caller needs them. |
| Jobs | [Oban](https://hexdocs.pm/oban/) | Insert a job in the transaction that changes the issue. Add retry limits, deduplication and inspection before adding a separate queue service. |
| Email | [Swoosh](https://hexdocs.pm/swoosh/), [Resend](https://resend.com/docs/) | Separate message construction from delivery. Assert the recipient and invitation link with a recording adapter. |
| Tests and tooling | [ExUnit](https://hexdocs.pm/ex_unit/), [Cargo](https://doc.rust-lang.org/cargo/) | Isolated fixtures, focused failure reports, reproducible dependencies and a short edit–test loop |

Keep general HTTP, time, randomness and codec primitives available without an application framework. Begin with project modules for application-specific behavior. Extract reusable packages when the public types and failure cases are clear. A package manager, Redis, OAuth, passkeys, a general workflow engine and a second database are not prerequisites for the first server.
