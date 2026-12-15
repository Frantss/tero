# Tracker: the integration application

[0006 · Web servers](README.md) · [Library guide](libraries.md) · [Host boundary](architecture.md)

Tracker is a small multi-tenant issue tracker inspired by Linear. A workspace owns projects, a project numbers its issues, and members discuss and assign work. A single action, assigning an issue, eventually exercises membership checks, a database transaction, an activity history and a notification that survives a worker restart.

Use a command-line HTTP client first. Keep the public REST API useful without a browser. Add an oRPC client to check the second transport, then a Tero frontend when it gives the component work a real consumer.

## First integration test

Run a built server process with a fresh in-memory store. Give the test a bounded startup wait and capture the server logs on failure.

1. Wait for `GET /health` to return 200. If the configured port is occupied, check that the second server reports startup failure.
2. Generate a title after startup. `POST /projects/TER/issues` with that title. Expect 201, an assigned number, the title and a `Location` header.
3. Send malformed JSON. Expect a stable 400 error. List the issues and verify that the failed request created nothing.
4. From a different client, fetch `Location`. Compare the project, number, title and state with the creation response. Fetch the same path with an extra segment and expect 404.
5. Hold one request open at a controllable test dependency. Confirm another request can finish. Trigger a defect in a test-only handler and verify that the server still answers health checks and returns the original issue.
6. Stop the process and verify that a fresh process can bind the port. The in-memory stage promises no persistence across restart.

This test needs a real listener, runtime input, JSON handling and shared request state. It needs no external account, database or frontend. Keep a smaller direct-handler test for rapid iteration. Make the first RPC crossover test issue its read from the actual creation response, without the serialization bridge from [0005](../0005-web-api/experiment.md).

## Grow the application one feature at a time

The order below expresses dependencies. It is not a release schedule. Keep each completed scenario running as later ones are added.

| User action | Library work it justifies | Evidence to keep |
|---|---|---|
| 1. Create, list and read issues | HTTP, JSON, typed routing, config, request logs | The process test above, plus RPC create → REST read and the reverse |
| 2. Return after restart | PostgreSQL, migrations, transactions, pooling | Restart the server and read the same issue. Concurrent creates receive distinct project numbers. A rolled-back write leaves no activity entry. |
| 3. Sign in and sign out | Password hashing, cookies, sessions, CSRF protection and request throttling | Rotate the session at login. Reject a revoked cookie. Reject unsafe cross-site writes. If the browser runs on another origin, test allowed and denied CORS preflights. |
| 4. Invite someone into a workspace | Membership policies, expiring tokens and a recording mail adapter | Accept the invitation once. Prove that a member of a different workspace cannot read the issue by guessing its number through either transport. |
| 5. Comment and attach a file | Storage capability and S3 presigning | Authorize before signing. Upload directly, verify the object before linking it, and deny access from another workspace. Test expiration with a controlled clock. |
| 6. Assign an issue and notify a member | Activity history, PostgreSQL jobs and email delivery | Commit the change and job together. A rollback creates neither. Restart the worker mid-delivery and check the retry and deduplication behavior. |
| 7. Integrate an external service | Scoped API keys, outbound HTTP, webhook signing and retries | A test receiver fails once, then accepts the same event ID. Confirm that revoking a key blocks the next call. |
| 8. Follow updates live | Server-sent events first, WebSockets if bidirectional traffic warrants them | A disconnected subscriber releases its resources. A slow subscriber cannot stall writes. |
| 9. Operate the service under load | Tracing, metrics, graceful shutdown and pool recovery | Repeat a measured workload, interrupt the database and inspect recovery. Publish latency, errors and resource use with the workload definition. |
| 10. Use a first-party client | Typed client wrappers and [0004](../0004-declarative-components/README.md) | Create and assign an issue in the browser. Confirm the same state over the independent REST client. |

## One test worth keeping permanently

Two members create issues in the same project at the same time. Both requests must succeed with distinct project-local numbers. Each returned URL must retrieve its own title. Repeat with a second project that can reuse the same numbers. Check the database constraint and transaction behavior on a real PostgreSQL instance. A serialized in-memory machine cannot establish those properties for a connection pool.

## How to use the results

Run direct library tests with fake handlers, host tests with a real process, and provider tests against disposable services. Report each separately. A fake S3 adapter cannot establish signature compatibility, and matching RPC and REST outputs do not prove that a denied request skipped the store.

For each stage, record the command, target, dependencies, observed result and smallest remaining obstacle. If the obstacle is a Reference gap, link the rule and open a focused decision. If it is application boilerplate, try a library change first. Keep the scenario runnable after the decision.

## Agent integration test

Ask an agent to add an assignment endpoint to [two different module layouts](rails.md#preserve-project-choice) with the same API contract. Check that both versions enforce the configured workspace policy over RPC and REST. Compare the module graph before and after the edit. The task fails if the agent bypasses a layer boundary, broadens the allowed dependencies or makes the endpoint public to get a passing test. A deliberate change to those constraints belongs in a separate task.
