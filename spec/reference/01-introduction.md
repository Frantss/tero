# 1. Introduction

Status: Approved.

## 1.1 What Tero is

Tero is a statically typed, effects-based, general-purpose programming language. Agents write Tero, and people review it. The language gives the writer strict constraints and one way to do each thing, so that the reviewer can understand code at a glance.

A function's signature states everything the function can do: its parameters, its result, the capabilities it uses (`needs`) and the ways it can fail (`fails`).

## 1.2 Who it's for

Tero is for command-line tools, backend services (HTTP handlers, background jobs, scheduled work), data processing (parsing, validating, transforming), long-running stateful processes, and concurrent I/O.

This reference is for compiler writers and for anyone who settles a question about the language. It isn't a tutorial.

## 1.3 Targets

An implementation builds native executables and WebAssembly modules. There is no JavaScript target. A program reaches C or JavaScript libraries only through capabilities that the host provides (chapter 16).

*Note:* the reference compiler is written in Rust and outputs C. clang builds native executables and WebAssembly from that C, and guarantees tail calls with `musttail`. This isn't normative.

## 1.4 Memory model

Tero is memory safe, with no heap allocator, no garbage collector, no reference counting and no lifetime annotations. Values are immutable and live on data stacks that the implementation manages: growing a value moves a pointer forward, and memory is freed when its scope ends. The implementation may reuse the memory of a value that is never used again, and the program can't observe it. The only mutable state is the state of a machine. Each machine has its own memory, and a transition builds the new state there and drops the old one. Concurrent tasks have separate memory and share state only through machines. Chapter 15 gives the rules.

## 1.5 Principles

[intro.principles.rank] **Approved.** The principles below are ranked. When two principles conflict, the higher one wins. Where a rule of this reference says "Forced by principle N", the ranking settles which principle applies.

1. **Safe by default.** An unwanted state can't be written. Memory errors, unhandled cases, missing values and unhandled failures are compile errors.
2. **Signatures tell the truth.** A signature states everything a function can do.
3. **Nothing hidden.** All behaviour comes from a visible call or form: no implicit conversions, no overloading, no hooks found by name, no code that runs on its own.
4. **Each line stands on its own.** A line can be understood from itself and the declarations it names.
5. **One way.** Each concept has exactly one form.
6. **Clear at a glance.** Every token tells the reader something.
7. **Every rule earns its place.** A rule exists only to prevent a silent bug.
8. **Predictable cost.** A reader can tell what a line costs: allocation, copying, waiting.
9. **Beautiful.** Code reads as balanced and calm. Used only after principles 1 to 8.
10. **Familiar when equal.** Between equally good designs, pick the one that users of TypeScript, Rust, Elixir, Koka, Unison, Haskell or Goose would recognise.

## 1.6 Non-goals

Out of scope:

- front-end UI, for now;
- a JavaScript target;
- operating system kernels, drivers and bare-metal embedded code.

Not in the language:

- macros, operator overloading, type classes, traits, or hooks found by name such as `to_string` or `equals`;
- mutable variables or mutable data outside machines;
- shared mutable memory between tasks: no locks, no atomics, no data races;
- a garbage collector, reference counting, manual allocation or lifetime annotations;
- null;
- unchecked failures;
- implicit conversions, including between number types;
- classes and inheritance;
- runtime reflection and a dynamic type such as `any`;
- direct calls into C or JavaScript;
- compile-time execution of a program's own code. *Note:* an implementation works out constants while compiling, from literals and prelude functions only ([bindings.constant.compile_time]);
- a loop form: repetition is recursion with guaranteed tail calls, and library functions such as `map`, `filter` and `reduce`;
- compatibility with the previous Tero design.
