# Rails as an example of ecosystem cohesion

[0006 · Web servers](README.md) · [Library guide](libraries.md) · [Tracker tests](tracker.md)

**Research note · 15 December 2026.** Use Rails to judge how well the Tero ecosystem works as a whole. Choose each library’s API and implementation independently, based on Tero’s semantics and the application’s needs.

## What makes Rails worth studying

[The Rails Doctrine](https://rubyonrails.org/doctrine) distinguishes choosing libraries that work together from choosing conventions within a library. The first is the useful comparison for Tero. The maintainers take responsibility for the experience of building, testing, operating and upgrading an application across package boundaries.

A few places to observe that experience:

- [Getting started](https://guides.rubyonrails.org/getting_started.html) follows a single application across routing, persistence, authentication, attachments and deployment. Developers can see how the pieces fit without assembling a stack from separate tutorials.
- [Integration testing](https://guides.rubyonrails.org/testing.html) and [instrumentation](https://guides.rubyonrails.org/active_support_instrumentation.html) support workflows that span several libraries.
- [Upgrade guidance](https://guides.rubyonrails.org/upgrading_ruby_on_rails.html) addresses an application as a whole, including changes in behavior across versions.

These are outcomes to compare. Rails’ project layout, conventions, APIs and internal mechanisms carry no special weight in Tero design decisions.

## What should work together in Tero?

Follow one Tracker action: **assign an issue and notify the new assignee**. The user sees one operation. Each handoff is a test of the ecosystem.

| Handoff | Evidence of a good fit |
|---|---|
| Authentication → web framework | RPC and REST pass the same typed principal to the same workspace policy. |
| Web framework → domain | Both transports produce the same assignment command. Client input cannot override the verified identity. |
| Domain → persistence → jobs | The assignment and pending notification commit together. A rollback leaves neither change. A worker restart preserves pending work. |
| Jobs → email | A retry carries the original event ID. A recording mail adapter can verify the recipient without an external service. |
| Server → worker → diagnostics | A developer can follow the assignment through delivery without logging credentials or message bodies. |
| Package upgrade → application | The same end-to-end test runs against the proposed combination of versions. A changed public response or delivery guarantee is visible before adoption. |

The test should expose repeated configuration, hand-written conversions and gaps in diagnostics. Fix the relevant library boundary before adding framework machinery.

## Preserve project choice

Run the same assignment task in two different module layouts. Give an agent the project’s explicit configuration and check whether it can add the feature without broadening dependencies, bypassing the workspace policy or registering an endpoint by accident. The framework should require neither a particular folder hierarchy nor a second description of the module graph.

Maintain a tested combination of packages, a walkthrough for the whole feature and a record of which versions passed together. Keep [library-specific references](libraries.md) separate from this ecosystem comparison.
