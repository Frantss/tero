# 0008 · A schema-driven configuration manager in Tero

**Status: Draft** · 15 December 2026

[Proposal index](../README.md) · [Resolution and trust boundaries](architecture.md) · [Reference fixtures and delivery](experiment.md)

## Decision requested

Build a standalone configuration tool in Tero as the first consumer of the [typed CLI builder](../0007-cli-builder/README.md). Read the existing [@env-spec syntax](https://varlock.dev/env-spec/reference/) and test a documented subset of [Varlock](https://varlock.dev/getting-started/introduction/) behavior. Start with a useful command: tell a developer or agent whether an application has the configuration it needs, without printing its credentials.

`config` is a working command name. A TypeScript application should be able to use the executable without adopting Tero. A Tero server should eventually use the same validation logic through a library, without spawning the CLI.

## One contract in the repository

A project commits a [`.env.schema` file](fixtures/.env.schema). The database URL comes from outside the repository. The initial example uses only public defaults.

```dotenv
# @defaultRequired @defaultSensitive
# ---

# @type=port @sensitive=false
PORT=3000

# @type=enum(dev,test,prod) @sensitive=false
APP_ENV=dev

# @type=boolean @sensitive=false
ENABLE_REGISTRATION=true

# @type=url
DATABASE_URL=
```

The root decorators mark entries as required and sensitive by default. The three public items explicitly override sensitivity. A developer can change a type, inspect the diff and run validation without editing a copy of the same rule in the CLI.

## Two different questions

**What does this application expect?** `config describe --format json` reads the schema alone. It can show key names, types, requiredness, sensitivity and allowed public choices. It must work without an environment file, a provider or network access. `config --describe` from 0007 describes the CLI itself.

**Can it start here?** `config check --format json` resolves the declared inputs and reports every invalid or missing item. For example, with the schema above and no database URL, the proposed stdout is:

```json
{
  "version": 1,
  "ok": false,
  "items": [
    {"key":"PORT","status":"valid","source":"schema"},
    {"key":"APP_ENV","status":"valid","source":"schema"},
    {"key":"ENABLE_REGISTRATION","status":"valid","source":"schema"},
    {"key":"DATABASE_URL","status":"missing","code":"REQUIRED"}
  ]
}
```

Exit 1 means the check failed. Exit 2 means an invalid invocation. Human output is the default. `-v` can add locations and resolution steps, never secret values. Machine-mode diagnostics use stable codes. The exit status and report make it possible to gate a deployment without parsing prose.

## Scope the commands by need

| Command | Purpose | Earliest useful implementation |
|---|---|---|
| `describe` | Inspect the project contract without resolving values | Parser and schema validation |
| `check` | Validate defaults and explicit overrides, then the process environment | First end-to-end milestone |
| `load` | Inspect resolved public values and sensitive-key status | After testing every output mode for disclosures |
| `diff` | Compare two explicitly selected configurations by key, type, source and status | After file layering. Do not reveal sensitive values or equality via hashes. |
| `codegen` | Produce Tero records and TypeScript declarations from the schema | After the supported type mapping is stable |
| `run -- tool arg` | Launch a process with validated configuration and preserve its argument boundaries | Requires a process host design. Independent of the first release. |

## What exists today

The [runnable Tero spike](spike/README.md) uses [0007’s CLI builder](../0007-cli-builder/spike/README.md) for `describe`, `check` and `load`. It matched the [five reference cases](experiment.md) against Varlock 1.26.0. The Wasm harness supplies synthetic inputs. Sensitive keys have no value in the output, even in verbose mode.

[0006](../0006-web-servers/README.md) supplies a later integration test: Tracker validates its settings before opening the listener. Keep the application’s choice of modules and handlers explicit. A configuration file cannot register a service or change a module dependency.

## Decision history

- **15 December 2026 · Draft opened.** Use Varlock as the behavioral reference for a stated subset. Keep schema inspection separate from secret resolution. Start with a standalone CLI and ordinary Tero library code.
- **15 December 2026 · [First spike](spike/README.md).** Validate a subset of @env-spec, compare resolution against Varlock and test file precedence, references and redaction.
