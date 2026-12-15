# Tero

Tero is a statically typed, effects-based, general-purpose programming language, defined by the specification in this repository. Agents write it and people review it, so it has one way to do each thing, and mistakes are compile errors instead of review findings.

- **Signatures tell the truth.** A function lists the capabilities it uses (`needs`) and the failures it can end with (`fails`).
- **Effects through handlers.** Files, the clock and the network are capabilities, and tests replace them with fakes.
- **Immutable data.** The only mutable state lives in built-in state machines.
- **No garbage collector.** Memory is freed when its scope ends.

The specification is a draft.

## Layout

- `spec/`: the Tero Reference, every rule of the language. Start with `spec/README.md`.
- `examples/`: six example programs written from the Reference, with their tests.
- [`proposals/`](proposals/README.md): design proposals and their status.
