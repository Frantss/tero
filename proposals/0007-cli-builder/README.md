# 0007 · A typed CLI builder in Tero

**Status: Draft** · 15 December 2026

[Proposal index](../README.md) · [Design and delivery](architecture.md) · [First experiment](experiment.md) · [Runnable builder spike](spike/README.md)

## Decision requested

Build the command-line layer of a configuration manager as a reusable Tero package. Give each command one inspectable definition for parsing, help, completion and machine-readable discovery. Keep execution in ordinary functions that declare their capabilities and failures.

The first user is an agent checking an application’s configuration. It needs to learn the available commands without reading environment values, distinguish a malformed invocation from invalid configuration, and pass arguments to a child process without changing them.

## What the caller sees

```sh
config --describe
config check --help
config check --format json -v
config run -- npm test -- --watch
```

These are target invocations. A user should be able to inspect `config check` on a machine with no project, no credentials and no network access. The final example passes five arguments to the child launcher, including the second `--`. Parsing them does not require a process launcher.

## What the author writes

The first experiment starts with a typed value. Each flag or choice supplies a pure update. The parser handles token order, aliases and duplicates. Application code never retrieves `format` from a string map.

```tero
type Format = | Table | Json;
type CheckOptions = { format: Format, verbose: Bool };

fn check_command() -> Command<CheckOptions> {
  return Command {
    name: "check",
    initial: CheckOptions { format: Format.Table, verbose: false },
    options: [
      Spec {
        long: "--format",
        short: "-f",
        kind: Kind.Choice { values: [
          Choice { label: "table", apply: (opts) => CheckOptions { ...opts, format: Format.Table } },
          Choice { label: "json", apply: (opts) => CheckOptions { ...opts, format: Format.Json } },
        ] },
      },
      Spec {
        long: "--verbose",
        short: "-v",
        kind: Kind.Flag { apply: (opts) => CheckOptions { ...opts, verbose: true } },
      },
    ],
  };
}
```

`parse(check_command(), args)` returns `CheckOptions` or fails with `Usage`. The application handles that failure before executing the command. The [complete source](prototype/check.tero) runs seven examples with the existing Wasm compiler. This proves the type flow for defaulted fields. It also makes the cost visible: even a two-option command is verbose.

Try shorter constructors for the metadata. Keep the conversion to a named record explicit until a simpler design proves it can preserve type checking, required arguments and useful diagnostics. Do not assume a generic builder can discover a record’s fields.

## One contract for people and agents

For `config check --describe`, a candidate output is:

```json
{
  "version": 1,
  "path": ["config", "check"],
  "options": [
    {"name":"--format","aliases":["-f"],"kind":"choice","choices":["table","json"],"default":"table"},
    {"name":"--verbose","aliases":["-v"],"kind":"flag","default":false}
  ],
  "positionals": [],
  "forwardAfterSeparator": false
}
```

This is the target, not output from the spike. The experiment stores defaults in the initial record. It cannot inspect those fields generically. The next design must represent a default once so both the parser and the description consume it. A hand-maintained second schema fails that test.

## References worth borrowing from

| Reference | Idea to evaluate |
|---|---|
| [Gunshi](https://github.com/kazupon/gunshi) and [Varlock’s run specification](https://github.com/dmno-dev/varlock/blob/main/packages/varlock/src/cli/commands/run.command-spec.ts) | Declarative command metadata and shared argument definitions that can be inspected before loading an implementation |
| [Effect CLI](https://www.npmjs.com/package/@effect/cli) and [cmd-ts](https://github.com/Schniz/cmd-ts) | Compose typed value parsers. Keep expected parse failures visible to the caller. |
| [Stricli](https://bloomberg.github.io/stricli/docs/getting-started/principles) | Keep routing, input conversion and execution context independently testable. |
| [Citty](https://github.com/unjs/citty) and [CAC](https://github.com/cacjs/cac) | Keep small commands small. Compare the source needed for a single leaf and a nested command. |
| [Commander](https://github.com/tj/commander.js) and [Yargs](https://github.com/yargs/yargs) | Compare familiar help output, option conventions and error handling. |

[0005](../0005-web-api/README.md) has a similar typed boundary. A CLI receives tokens, whereas a web endpoint receives requests. Build them independently before sharing abstractions. The CLI package does not need a compiler extension, a parser written in Rust, a terminal widget system or a plugin loader.

## Decision history

- **15 December 2026 · Draft opened.** Use a configuration manager as the first consumer. Test typed parsing in ordinary Tero before choosing the public builder API.
- **15 December 2026 · [Builder spike](spike/README.md).** Test a typed command tree, shared terminal adapter and two consumers. The Wasm experiment uses a supplied argument handler and a provisional array format for machine descriptions.
