# Tero

Tero is a statically typed, effects-based, general-purpose programming language. Agents write it and people review it, so it has one way to do each thing, and the compiler rejects mistakes instead of leaving them to review.

- **Signatures tell the truth.** A function lists the capabilities it uses (`needs`) and the failures it can end with (`fails`).
- **Effects through handlers.** Files, the clock, the network and the database are capabilities. Tests replace them with fakes.
- **Immutable data.** The only mutable state lives in built-in state machines.
- **No garbage collector.** Memory is freed when its scope ends.
- **Compiles to C.** Native executables and WebAssembly.

Tero is in design. The specification is a draft, and there is no compiler yet.

## Layout

- `spec/`: the Tero Reference, every rule of the language. Start with `spec/README.md`.
- `examples/`: six example programs, with their tests.