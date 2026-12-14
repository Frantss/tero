# Tero

Tero is a statically typed, effects-based, general-purpose programming language. Agents write it and people review it. It compiles to C, and clang builds native executables and WebAssembly from that C.

## Status

The language is specified and has no compiler yet. The Reference is version 0.1, a draft. A first compiler is the next step.

## Layout

| Folder | Holds |
|---|---|
| `spec/` | the Tero Reference: every rule of the language, with a rule ID and a status. Start with `spec/README.md`. |
| `examples/` | six programs written from the Reference, with their tests. |

## Reading the spec

1. Read `spec/reference/00-status.md` to `02-notation.md`: statuses, principles and notation.
2. Each rule has an ID and a status, such as `[failures.try.marked] **Approved.**`.
3. Annex A has the grammar, Annex B the rules a program can break, Annex C what's still open, and Annex D the glossary and rule index.