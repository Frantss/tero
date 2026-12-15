# From a schema to validated configuration

[0008 · Configuration manager](README.md) · [Fixtures and delivery](experiment.md)

## Compatibility has three parts

1. **Syntax.** [@env-spec](https://varlock.dev/env-spec/reference/) defines the structure of items, comments, decorators and expressions. It does not define the meaning of every decorator or function.
2. **Resolution.** Use [Varlock’s schema](https://varlock.dev/guides/schema/) and [environment](https://varlock.dev/guides/environments/) behavior as the comparison target. Pin the reference version for fixtures. Report compatibility per feature.
3. **Presentation.** Design command names, exit behavior, diagnostic codes and agent reports for the Tero tool. Preserve useful distinctions such as missing versus invalid without reproducing Varlock’s terminal output.

The pilot accepts a root header terminated by `# ---`, item comments, simple `KEY=value` entries, `@defaultRequired`, `@defaultSensitive`, per-item `@required` and `@sensitive` booleans, and `@type` for strings, ports, booleans, URLs and literal enums. Begin with the exact forms in the [fixture](fixtures/.env.schema). Record the accepted grammar as it expands.

Report unsupported decorators, provider calls, interpolation, quoting forms and multiline forms outside the implemented subset at their source locations. Never reinterpret an unsupported expression as a literal or ignore a sensitivity directive. Reject duplicate declarations in one schema. Document deliberate differences from the pinned reference.

## Separate inspection from resolution

| Step | Inputs | Result |
|---|---|---|
| Parse | Schema text and source identity | Items, decorator arguments, value expressions and source spans |
| Check | Parsed items | Unique keys, typed rules and explicit sensitivity and requiredness |
| Inspect | Checked schema | Public metadata for `describe` and code generation |
| Resolve | Checked schema plus selected value sources | Per-key candidate, provenance and sensitivity |
| Validate | Candidates and typed rules | Validated application data or a collection of structured problems |
| Report | A restricted projection of the result | Table or versioned JSON suitable for an agent |

The parser and validator should be ordinary functions. Separate file reads, environment lookup and provider calls behind capabilities. Keep inspection usable with no `Env` or provider handler. When collecting values, look up only declared keys. A missing value, an explicit empty string and a malformed value are distinct inputs. Do not silently replace an invalid override with a working default.

In the first executable, process values take precedence over schema defaults. Add one explicitly selected values file next, between those two sources. Its assignments supply values and cannot weaken schema constraints. Expand to named environments only with precedence fixtures, including empty overrides. Do not claim full Varlock file discovery from that two-source experiment.

For later interpolation, build the dependency graph after selecting source expressions. Detect cycles and missing references before fetching providers. Report the path of keys involved. Sensitivity propagates through references and transformations. An explicitly public destination that depends on a sensitive source must fail rather than expose the result.

## Secret handling

Use [Varlock’s agent workflow](https://varlock.dev/guides/ai-tools/) as the usability reference. A tool can control its own output. It cannot protect a plaintext file from an agent with permission to read that file.

- Keep the committed schema free of real credentials. Resolve credentials in a trusted environment. Reading metadata must never trigger a provider call.
- Give renderers a report type containing only approved metadata, status, codes and public values when requested. Omit secret prefixes, suffixes, lengths and raw provider errors. Never serialize the internal candidate map to make a report.
- A failed conversion may contain the rejected input. Convert it to a stable code before it reaches logs, diagnostics, machine output or tracing. Report the key and source location without an excerpt of the value. Treat untrusted provider messages and source lines the same way.
- Test with distinctive synthetic canaries in direct, derived and invalid values. Capture stdout, stderr, traces and generated files. Test help and verbose paths. A type named `Secret` is not proof of redaction. `[types.opaque.build]` limits construction, not disclosure.
- Start with local validation. A future provider adapter needs explicit permissions, cancellation, timeouts and a fake. Do not execute commands embedded in a schema during inspection.

## Generated interfaces

Following [Varlock code generation](https://varlock.dev/guides/code-generation/), derive files from the checked schema alone. Changes to a developer’s credentials must never change generated source. Reject naming collisions after conversion to Tero identifiers, and preserve wire names explicitly.

| Schema item | Proposed Tero target | TypeScript target for decoded data |
|---|---|---|
| `PORT` | Validated `Port` or checked `Int` | `number` |
| `APP_ENV` | Sum with `Dev`, `Test`, `Prod` | `"dev" \| "test" \| "prod"` |
| `ENABLE_REGISTRATION` | `Bool` | `boolean` |
| `DATABASE_URL` | Sensitive URL wrapper for a trusted adapter | Sensitive wrapper with explicit access |

A raw process environment still contains strings. Never declare a coerced boolean or number on a raw string lookup. TypeScript declarations need a matching decoder. Tero consumers should be able to load and validate once in `main`, then pass only the fields each adapter needs. Test schema-only edits with both consumers. Compare ordinary source generation with [0002](../0002-checked-literals/README.md) only if generated files cause a demonstrated problem.

## Host and process boundary

[Chapter 19](../../spec/reference/19-standard-modules.md) describes provisional `[host.fs.text]`, `[host.fs.fake]`, `[host.env.operations]` and `[host.env.no_set]`. `run` cannot be implemented by mutating the parent process environment. It needs a child-process interface with explicit argument and environment vectors, inheritance policy, stream handling, cancellation, signals and exit reporting. Keep sensitive values out of command arguments. Passing a secret to a child gives that child access to it; a parent cannot promise that an arbitrary child will never disclose it.

[0007](../0007-cli-builder/architecture.md) owns parsing up to `--`. The launcher owns the resulting argument vector. Neither stage may turn the vector into a shell command. The proposed `run` command remains out of scope until the host boundary is settled.
