# Annex D. Glossary and rule index

Status: Draft.

## D.1 Glossary

The glossary isn't normative. Each entry names the chapter or section that defines the term.

| Term | Meaning |
|---|---|
| Address | An immutable value of type `Address<M>` that refers to one running machine. Every copy refers to the same machine (13.13). |
| Approved, Provisional, Draft, Open, On hold | The status of a rule (chapter 0). |
| Block | Statements in braces. A block gives its value with a final `return`, or ends with `fail` (8.4). |
| Brand | A type that wraps one value of another type, declared `type Name = brand T;`. It is a different type from the one it wraps (6.8). |
| Bytes | The immutable sequence of bytes of `"@tero/host"`, used by `Net` and `Random` (19.6). |
| Capability | A named set of operations through which code reaches something outside itself or outside its own logic. An effect declaration, a machine and `Tasks` are capabilities. A function lists the capabilities it uses in its `needs` line (chapter 11). |
| catch | The one built-in handler of failures. Before a call, it turns the call's outcome into a `Result` (12.6). |
| Check | A call that can fail with `ExpectFailure`, or a `check` statement that runs a suite. Every test holds at least one (18.3, 18.5). |
| Cleanup | The block of a handler that runs once when the handler's region ends, whatever the reason. It can't fail (11.5). |
| Clock | The host capability that gives the current time in a zone and waits. It's Temporal's `Temporal.Now` with `wait` (16.1). |
| Compare function | A function of type `(T, T) => Ordering` that says which of two values comes first. Sorting takes one (17.12). |
| Compile error | A program that breaks a rule this way isn't accepted by the implementation (2.2). |
| Constant | A top-level `let`. An implementation works out its value while compiling (8.5). |
| Context | The record of data that a machine keeps across all its states. Inside a machine, `context` reads it. `initial` makes it and `set` changes it (13.2). |
| Data stack | Memory that the implementation manages for values. Growing a value moves a pointer forward, and the end of an activation, a task or a machine step frees the memory (15.2). |
| Defect | A bug or exhausted resources at run time, such as integer overflow or running out of stack. It isn't an effect and isn't in signatures. It stops the program, or only the current request inside the host's server handler (12.12, 15.8). |
| done | A machine operation that waits until the machine reaches a final state and gives its final snapshot. It can't fail (13.12). |
| Effect | Something a function does besides giving a value. Tero has two kinds: using a capability and failing. |
| Effect declaration | The `effect` form that declares a capability and its operations (11.2). |
| Entry point | `fn main() -> ExitCode`. Only it puts the host's real handlers in place (10.8, 16.2). |
| Event | A value sent to a machine with `send` or `wait`. Each state handles every event with an `on` line (13.4). |
| ExpectFailure | The failure type of every check in `"@tero/test"`: one variant, `Mismatch`, with the path and the expected and actual values as text (18.9). |
| Exports | The child modules that a module file makes visible outside its module, by folder name (4.5). |
| fails line | The line above a declaration that lists every failure type it can end with (10.2, 12.3). |
| Failure | A value of a sum type that a function ends with instead of returning. It is listed in the `fails` line and is marked with `try` or handled with `catch` at each call (chapter 12). |
| Fake | A handler that a test puts in place of a real handler. Every standard capability has one in `@tero/test`, named `fake_` and the capability's name (18.4). |
| Final state | A state, declared `final state Name;`, that ends the machine. `done` gives a snapshot whose state is a final state (13.3). |
| Free function | A function that belongs to no type namespace. It is called by its bare name (10.3). |
| Function value | A function written in place, `(x) => ...`. Its capabilities belong to where it is written. It can't fail (7.10, 12.10). |
| Guard | A `when` condition on a match arm or an `on` line. A guarded arm never counts toward covering every case (9.9). |
| Handler | A declaration, `handler name(...) -> Capability { ... }`, that gives a capability's operations their meaning. `with` puts it in place (11.5). |
| Handler group | A handler declaration whose body is only `with` statements, so that one `with` puts several handlers in place (11.6a). |
| Host | The environment that runs a program: an operating system or a WebAssembly runtime. It provides the real handlers of the outside capabilities (chapter 16). |
| Integration test | A test declared `integration test`. It's an entry point, so it may put the host's real handlers in place (18.2). |
| Json | The JSON tree type of `"@tero/json"`. Numbers are `Decimal` and objects are maps in insertion order (19.9). |
| Layer | A variant of the project's `Layer` type, listed in `layers` in the project file from top to bottom. A module's `uses` names only modules in its own layer or lower ones (4.6, 4.7). |
| Machine | The only mutable state in a program: a declared set of states, a context and transitions, which handles events one at a time in its own memory. A machine is also a capability (chapter 13). |
| Module | A folder of `.tero` files. Its files see each other's declarations. It is internal unless it is visible to the importer (4.1, 4.5). |
| Module file | A module's `mod.tero`. It gives the module's layer, `uses` and `exports` as a literal returned by `fn module()` (4.6). |
| needs line | The line above a declaration that lists every capability its body uses (10.2, 11.3). |
| NonZero | The type `NonZero<T>` of values of `T` that aren't zero. The divisor of `/` has this type (6.15). |
| Opaque type | A type declared with `opaque`. Only its own module can build its values (6.9). |
| Operation | One entry of a capability, such as `Clock.instant()`. A call to it returns exactly once, unless it fails (11.2, 11.5). |
| Ordering | The prelude sum type `Less | Equal | Greater` that a compare function gives (17.12). |
| Package | A dependency listed, with an exact version, in the project file. Its modules are imported with a path string that starts with `@`, such as `"@stripe/charges"` (4.3, 4.6). |
| Pattern | A form that matches a value and may bind names, used by `match`, `let`, `on` lines and work arms (chapter 9). |
| Pipe | An expression `value \|> step(%) \|> step(%)` that passes a value through two or more calls, top to bottom (7.8). |
| Placeholder | The token `%` in a pipe step. It marks where the value from the step before goes (7.8). |
| Prelude | The built-in types and their operations, in scope in every file without an import (4.9, chapter 17). |
| Project | A program and its project file, `project.tero`, whose `fn project()` returns a literal with the project's name, layers and packages (4.6). |
| Real handler | A handler of `"@tero/host"` named `native_` and the capability's name. Only an entry point puts it in place (16.2, 19.1). |
| Region | (1) The code that a `with` covers. Every call to the capability inside it uses that handler (11.6). (2) The memory of one machine (15.4). |
| Rejection | A typed reason with which a machine refuses an event, written `reject value`. `wait` gets it as a failure (13.5). |
| Scope | (1) The part of a program where a name can be used (5.4). (2) The extent of one call to `Tasks.all`, `Tasks.first` or `Tasks.within`, which returns only when all its work has ended (14.6). (3) For memory, an activation, a task or a machine step (15.2). |
| send | A machine operation that queues an event and returns at once (13.12). |
| Signature | A function's `needs` line, `fails` line, name, parameters and return type. It states everything the function can do. |
| Snapshot | A copy of a machine's state and context, of type `Snapshot<M>`, given by `wait` and `snapshot`; `done` gives a `FinalSnapshot<M>` (13.13). Also the machine operation `snapshot`, which waits until every event queued before it has been handled and gives the current snapshot (13.12). |
| Standard module | A module that ships with the compiler, imported with an `@tero` path: `"@tero/build"`, `"@tero/host"`, `"@tero/json"` and `"@tero/test"` (chapter 19). |
| start | A machine operation that starts a machine and gives its address. Also, inside a machine, the keyword that marks the start state (13.3, 13.12). |
| State | One of the named states of a machine. It may hold fields that the transition into it gives (13.3). |
| Steady time | Time that only moves forward and that changes to the wall clock don't move. Timers, `Tasks.within` and `Clock.wait` measure it (16.1). |
| Suite | A named group of test cases, declared with `suite` and run from a test with `check` (18.5). |
| Sum type | A type whose value is exactly one of its variants (6.6). Only sum types can be failed with. |
| Tag | A type argument on a capability, `Db<Primary>`, so that several handlers of one capability can be in place at once (11.4). |
| Tail call | A call in tail position. It uses no stack space (10.7). |
| Task | One run of the function given to `Tasks.all` or `Tasks.first`. Tasks have separate memory and can't fail (chapter 14). |
| Tasks | The built-in capability that runs work concurrently, with the operations `all`, `first` and `within` (chapter 14). |
| Test file | A file whose name ends in `_test.tero`. Only it can declare tests and suites (18.2). |
| Tier | Core, Common or Nice: how widely the surveyed standard libraries have a library function, and the order in which an implementation provides it (17.1). |
| Time literal | `@` followed by ISO 8601 text, checked at compile time: `@2026-12-14`, `@09:00`, `@2026-12-14T09:00`, `@2026-12-14T08:00:00Z` (3.13). |
| Time types | The prelude types that follow the JavaScript Temporal API: `Instant`, `ZonedDateTime`, `DateTime`, `Date`, `Time`, `YearMonth`, `MonthDay`, `Duration` and `TimeZone` (17.6). |
| Timer | An `after duration => outcome;` item of a state. It starts when the machine enters the state (13.8). |
| Transition | The outcome of an `on` line, a work arm or a timer: a target state or `stay`, with an optional `set`. A transition is pure (13.5, 13.6). |
| try | The mark on a call that can fail. When the call fails, the current function fails with the same value (12.5). |
| Type namespace | The functions that belong to a type, declared `fn Type.name(...)` and called `Type.name(...)` (5.3, 10.3). |
| Type pattern | A pattern that is the name of one member of a union of failure types. It matches every value of that member (9.7). |
| Union | `A \| B`, two or more sum types. It appears only as the error type of a `Result` and in `catch<...>` (6.12, 12.7). |
| uses | The modules and packages that a module may import, listed in its module file (4.7). |
| Variant | One case of a sum type, always written qualified by its type: `Stage.Final { sent_on }` (6.7). |
| Visible | Said of a module that another module may import: a child, a sibling, a sibling of an ancestor, or a module reached through exports (4.5). |
| wait | A machine operation that sends an event and waits until the machine has handled it. It gives a snapshot, or fails with the rejection or `MachineEnded` (13.12). Not `Clock.wait` (16.1). |
| with | The form that puts a handler in place, as a statement for the rest of the block or as a block (11.6). |
| Work | A `work catch call { arms }` item of a state. It is the only capability call in a machine. It starts on entering the state, and its arms match the call's Result (13.7). |

## D.2 Rule index

Every rule ID, in the order of the chapters: 995 rules, 529 Approved, 325 Provisional, 126 Draft and 15 Open. None is On hold.

| Rule | Status | Section |
|---|---|---|
| [intro.principles.rank] | Approved | 1.5 Principles |
| [notation.rule.id] | Approved | 2.1 Rule IDs |
| [notation.wording] | Approved | 2.2 Wording |
| [notation.status] | Approved | 2.3 Status |
| [notation.grammar] | Approved | 2.4 Grammar |
| [notation.examples] | Approved | 2.5 Examples |
| [lexical.source.encoding] | Provisional | 3.1 Source files |
| [lexical.source.line_end] | Provisional | 3.1 Source files |
| [lexical.space.separator] | Approved | 3.2 Whitespace and line breaks |
| [lexical.space.line_break] | Approved | 3.2 Whitespace and line breaks |
| [lexical.space.indentation] | Draft | 3.2 Whitespace and line breaks |
| [lexical.space.tab] | Provisional | 3.2 Whitespace and line breaks |
| [lexical.comment.line] | Approved | 3.3 Comments |
| [lexical.comment.no_block] | Approved | 3.3 Comments |
| [lexical.comment.no_doc] | Approved | 3.3 Comments |
| [lexical.comment.in_string] | Approved | 3.3 Comments |
| [lexical.name.forms] | Approved | 3.4 Names |
| [lexical.name.keyword] | Approved | 3.4 Names |
| [lexical.name.digits] | Provisional | 3.4 Names |
| [lexical.name.letters] | Provisional | 3.4 Names |
| [lexical.name.acronym] | Provisional | 3.4 Names |
| [lexical.name.single_letter] | Draft | 3.4 Names |
| [lexical.name.wildcard] | Draft | 3.4 Names |
| [lexical.bool.literal] | Approved | 3.5 Boolean and unit literals |
| [lexical.unit.literal] | Approved | 3.5 Boolean and unit literals |
| [lexical.number.suffix] | Approved | 3.6 Number literals |
| [lexical.number.grouping] | Approved | 3.6 Number literals |
| [lexical.number.no_space] | Draft | 3.6 Number literals |
| [lexical.number.fraction_form] | Provisional | 3.6 Number literals |
| [lexical.number.fraction_grouping] | Provisional | 3.6 Number literals |
| [lexical.number.leading_zero] | Provisional | 3.6 Number literals |
| [lexical.number.bases] | Provisional | 3.6 Number literals |
| [lexical.number.exponent] | Provisional | 3.6 Number literals |
| [lexical.number.negative] | Provisional | 3.6 Number literals |
| [lexical.number.range] | Provisional | 3.6 Number literals |
| [lexical.string.quotes] | Approved | 3.7 String literals |
| [lexical.string.one_line] | Approved | 3.7 String literals |
| [lexical.string.escapes] | Approved | 3.7 String literals |
| [lexical.string.escape_closed] | Draft | 3.7 String literals |
| [lexical.string.brace] | Draft | 3.7 String literals |
| [lexical.string.close_brace] | Provisional | 3.7 String literals |
| [lexical.string.unicode_escape] | Provisional | 3.7 String literals |
| [lexical.multi_line.backtick] | Approved | 3.8 Multi-line string literals |
| [lexical.multi_line.span] | Approved | 3.8 Multi-line string literals |
| [lexical.multi_line.indent] | Approved | 3.8 Multi-line string literals |
| [lexical.multi_line.interpolation] | Approved | 3.8 Multi-line string literals |
| [lexical.multi_line.edges] | Provisional | 3.8 Multi-line string literals |
| [lexical.multi_line.blank_lines] | Provisional | 3.8 Multi-line string literals |
| [lexical.multi_line.escapes] | Provisional | 3.8 Multi-line string literals |
| [lexical.multi_line.mixed_indent] | Provisional | 3.8 Multi-line string literals |
| [lexical.interpolation.form] | Approved | 3.9 Interpolation |
| [lexical.interpolation.printable] | Approved | 3.9 Interpolation |
| [lexical.interpolation.not_printable] | Provisional | 3.9 Interpolation |
| [lexical.interpolation.text] | Provisional | 3.9 Interpolation |
| [lexical.interpolation.spacing] | Provisional | 3.9 Interpolation |
| [lexical.token.list] | Approved | 3.10 Operators and punctuation |
| [lexical.token.words] | Approved | 3.10 Operators and punctuation |
| [lexical.token.longest] | Provisional | 3.10 Operators and punctuation |
| [lexical.token.hash] | Provisional | 3.10 Operators and punctuation |
| [lexical.token.angle] | Provisional | 3.10 Operators and punctuation |
| [lexical.end.semicolon] | Approved | 3.11 Terminators |
| [lexical.end.block_declaration] | Approved | 3.11 Terminators |
| [lexical.end.test_declaration] | Provisional | 3.11 Terminators |
| [lexical.end.semicolon_declaration] | Approved | 3.11 Terminators |
| [lexical.end.signature_lines] | Approved | 3.11 Terminators |
| [lexical.comma.multi_line] | Approved | 3.12 Comma-separated lists |
| [lexical.comma.one_line] | Approved | 3.12 Comma-separated lists |
| [lexical.comma.breaking] | Provisional | 3.12 Comma-separated lists |
| [lexical.time.form] | Approved | 3.13 Time literals |
| [lexical.time.checked] | Approved | 3.13 Time literals |
| [lexical.time.no_zoned] | Approved | 3.13 Time literals |
| [lexical.time.fraction] | Draft | 3.13 Time literals |
| [lexical.time.extended_year] | Provisional | 3.13 Time literals |
| [lexical.time.forms_only] | Draft | 3.13 Time literals |
| [lexical.time.at_digit] | Draft | 3.13 Time literals |
| [modules.module.folder] | Approved | 4.1 Modules and files |
| [modules.module.shared] | Approved | 4.1 Modules and files |
| [modules.module.order] | Draft | 4.1 Modules and files |
| [modules.module.unique] | Draft | 4.1 Modules and files |
| [modules.file.name] | Approved | 4.1 Modules and files |
| [modules.file.not_in_path] | Approved | 4.1 Modules and files |
| [modules.file.build] | Approved | 4.1 Modules and files |
| [modules.module.empty_folder] | Provisional | 4.1 Modules and files |
| [modules.module.gap] | Draft | 4.1 Modules and files |
| [modules.module.root] | Provisional | 4.1 Modules and files |
| [modules.import.top] | Approved | 4.2 Imports |
| [modules.import.one_module] | Approved | 4.2 Imports |
| [modules.import.by_name] | Approved | 4.2 Imports |
| [modules.import.rename] | Approved | 4.2 Imports |
| [modules.import.type_namespace] | Approved | 4.2 Imports |
| [modules.import.free] | Approved | 4.2 Imports |
| [modules.import.member] | Draft | 4.2 Imports |
| [modules.import.collision_kind] | Provisional | 4.2 Imports |
| [modules.import.collision_which] | Provisional | 4.2 Imports |
| [modules.import.repeat] | Provisional | 4.2 Imports |
| [modules.import.unused] | Provisional | 4.2 Imports |
| [modules.path.string] | Approved | 4.3 Module paths |
| [modules.path.plain] | Draft | 4.3 Module paths |
| [modules.path.project] | Approved | 4.3 Module paths |
| [modules.path.package] | Approved | 4.3 Module paths |
| [modules.path.project_file] | Approved | 4.3 Module paths |
| [modules.path.project_reserved] | Draft | 4.3 Module paths |
| [modules.path.standard] | Approved | 4.3 Module paths |
| [modules.path.tero_reserved] | Draft | 4.3 Module paths |
| [modules.path.folder_case] | Draft | 4.3 Module paths |
| [modules.path.unknown] | Draft | 4.3 Module paths |
| [modules.path.package_root] | Draft | 4.3 Module paths |
| [modules.path.relative] | Provisional | 4.3 Module paths |
| [modules.cycle.none] | Approved | 4.4 Import cycles |
| [modules.visible.internal] | Approved | 4.5 Visibility and exports |
| [modules.visible.near] | Approved | 4.5 Visibility and exports |
| [modules.visible.export] | Approved | 4.5 Visibility and exports |
| [modules.visible.chain] | Draft | 4.5 Visibility and exports |
| [modules.visible.ancestor] | Draft | 4.5 Visibility and exports |
| [modules.visible.package] | Draft | 4.5 Visibility and exports |
| [modules.visible.declarations] | Draft | 4.5 Visibility and exports |
| [modules.export.children] | Approved | 4.5 Visibility and exports |
| [modules.export.path] | Approved | 4.5 Visibility and exports |
| [modules.export.no_names] | Approved | 4.5 Visibility and exports |
| [modules.project.file] | Approved | Both files |
| [modules.project.root] | Provisional | Both files |
| [modules.mod.file] | Approved | Both files |
| [modules.build.form] | Approved | Both files |
| [modules.build.literal] | Approved | Both files |
| [modules.build.no_run] | Approved | Both files |
| [modules.build.other] | Approved | Both files |
| [modules.build.imports] | Draft | Both files |
| [modules.build.apart] | Draft | Both files |
| [modules.project.type] | Approved | The project file |
| [modules.project.layer_type] | Approved | The project file |
| [modules.project.layer_variants] | Draft | The project file |
| [modules.project.import] | Approved | The project file |
| [modules.project.packages] | Approved | The project file |
| [modules.project.exact] | Approved | The project file |
| [modules.project.package_unique] | Draft | The project file |
| [modules.project.version_form] | Open | The project file |
| [modules.project.source] | Open | The project file |
| [modules.project.name_use] | Open | The project file |
| [modules.project.transitive] | Open | The project file |
| [modules.mod.type] | Approved | Module files |
| [modules.mod.missing] | Approved | Module files |
| [modules.mod.top_level] | Provisional | Module files |
| [modules.layer.order] | Approved | 4.7 Layers and uses |
| [modules.layer.of_module] | Approved | 4.7 Layers and uses |
| [modules.uses.list] | Approved | 4.7 Layers and uses |
| [modules.uses.check] | Approved | 4.7 Layers and uses |
| [modules.uses.import] | Approved | 4.7 Layers and uses |
| [modules.layer.downward] | Approved | 4.7 Layers and uses |
| [modules.uses.covers] | Draft | 4.7 Layers and uses |
| [modules.uses.own] | Draft | 4.7 Layers and uses |
| [modules.layer.packages] | Draft | 4.7 Layers and uses |
| [modules.program.whole] | Approved | 4.8 Whole-program compilation |
| [modules.program.specialise] | Approved | 4.8 Whole-program compilation |
| [modules.program.drop_unused] | Approved | 4.8 Whole-program compilation |
| [names.case.snake] | Approved | 5.1 The case of names |
| [names.case.pascal] | Approved | 5.1 The case of names |
| [names.case.productions] | Approved | 5.1 The case of names |
| [names.case.enforced] | Approved | 5.1 The case of names |
| [names.case.state] | Draft | 5.1 The case of names |
| [names.case.type_parameter] | Draft | 5.1 The case of names |
| [names.case.project] | Open | 5.1 The case of names |
| [names.case.layer] | Draft | 5.1 The case of names |
| [names.case.package] | Draft | 5.1 The case of names |
| [names.space.by_case] | Draft | 5.2 Namespaces |
| [names.space.pascal_top] | Draft | 5.2 Namespaces |
| [names.space.snake_top] | Draft | 5.2 Namespaces |
| [names.space.members] | Approved | 5.2 Namespaces |
| [names.space.member_unique] | Draft | 5.2 Namespaces |
| [names.scope.module] | Approved | 5.4 Scopes |
| [names.scope.module_order] | Draft | 5.4 Scopes |
| [names.scope.unknown] | Provisional | 5.4 Scopes |
| [names.scope.import_file] | Provisional | 5.4 Scopes |
| [names.scope.parameter] | Draft | 5.4 Scopes |
| [names.scope.let] | Provisional | 5.4 Scopes |
| [names.scope.block] | Draft | 5.4 Scopes |
| [names.scope.arm] | Draft | 5.4 Scopes |
| [names.scope.function_value] | Approved | 5.4 Scopes |
| [names.scope.handler_setup] | Approved | 5.4 Scopes |
| [names.scope.handler_parameter] | Provisional | 5.4 Scopes |
| [names.scope.machine_parameter] | Approved | 5.4 Scopes |
| [names.scope.machine_context] | Approved | 5.4 Scopes |
| [names.scope.state_field] | Approved | 5.4 Scopes |
| [names.scope.state_name] | Approved | 5.4 Scopes |
| [names.shadow.none] | Approved | 5.5 No shadowing |
| [names.shadow.function_value] | Draft | 5.5 No shadowing |
| [names.shadow.top_level] | Provisional | 5.5 No shadowing |
| [names.shadow.arms] | Provisional | 5.5 No shadowing |
| [names.unused.binding] | Approved | 5.6 Unused names |
| [names.unused.parameter] | Provisional | 5.6 Unused names |
| [names.unused.top_level] | Open | 5.6 Unused names |
| [names.keyword.list] | Approved | 5.7 Keywords |
| [names.keyword.else_for] | Provisional | 5.7 Keywords |
| [names.keyword.reserved] | Draft | 5.7 Keywords |
| [names.keyword.after_dot] | Provisional | 5.7 Keywords |
| [names.keyword.contextual] | Approved | 5.8 Contextual keywords |
| [names.keyword.contextual_outside] | Approved | 5.8 Contextual keywords |
| [names.keyword.contextual_inside] | Approved | 5.8 Contextual keywords |
| [names.keyword.contextual_field] | Provisional | 5.8 Contextual keywords |
| [names.keyword.test_files] | Provisional | 5.8 Contextual keywords |
| [names.keyword.build_files] | Provisional | 5.8 Contextual keywords |
| [types.static.checked] | Approved | 6.1 Type system basics |
| [types.static.erased] | Approved | 6.1 Type system basics |
| [types.value.immutable] | Approved | 6.1 Type system basics |
| [types.nominal] | Approved | 6.1 Type system basics |
| [types.conversion.none] | Approved | 6.1 Type system basics |
| [types.subtype.none] | Draft | 6.1 Type system basics |
| [types.null.none] | Approved | 6.1 Type system basics |
| [types.infer.body] | Approved | 6.1 Type system basics |
| [types.infer.unresolved] | Draft | 6.1 Type system basics |
| [types.primitive.set] | Approved | 6.2 Primitive types |
| [types.int.range] | Approved | 6.2 Primitive types |
| [types.float.ieee] | Approved | 6.2 Primitive types |
| [types.decimal.exact] | Approved | 6.2 Primitive types |
| [types.decimal.precision] | Approved | 6.2 Primitive types |
| [types.string.utf8] | Approved | 6.2 Primitive types |
| [types.unit] | Approved | 6.2 Primitive types |
| [types.never] | Approved | 6.2 Primitive types |
| [types.prelude.time] | Approved | 6.2 Primitive types |
| [types.literal.type] | Approved | 6.3 Literals |
| [types.literal.int.fraction] | Draft | 6.3 Literals |
| [types.decl.form] | Approved | 6.4 Type declarations and type expressions |
| [types.alias.none] | Approved | 6.4 Type declarations and type expressions |
| [types.decl.recursive] | Provisional | 6.4 Type declarations and type expressions |
| [types.decl.recursive_sum] | Provisional | 6.4 Type declarations and type expressions |
| [types.record.fields] | Approved | 6.5 Records |
| [types.record.build] | Approved | 6.5 Records |
| [types.record.shorthand] | Approved | 6.5 Records |
| [types.record.complete] | Draft | 6.5 Records |
| [types.record.field.duplicate] | Draft | 6.5 Records |
| [types.record.spread] | Approved | 6.5 Records |
| [types.record.spread.type] | Draft | 6.5 Records |
| [types.record.spread.form] | Provisional | 6.5 Records |
| [types.record.read] | Approved | 6.5 Records |
| [types.record.empty] | Approved | 6.5 Records |
| [types.tuple.none] | Approved | 6.5 Records |
| [types.sum.form] | Approved | 6.6 Sum types |
| [types.sum.value] | Approved | 6.6 Sum types |
| [types.sum.variant.notype] | Draft | 6.6 Sum types |
| [types.sum.variant.empty] | Provisional | 6.6 Sum types |
| [types.variant.qualified] | Approved | 6.7 Qualified variants |
| [types.variant.nofields] | Approved | 6.7 Qualified variants |
| [types.variant.build] | Draft | 6.7 Qualified variants |
| [types.variant.spread] | Provisional | 6.7 Qualified variants |
| [types.variant.generic] | Provisional | 6.7 Qualified variants |
| [types.brand.form] | Approved | 6.8 Brands |
| [types.brand.build] | Approved | 6.8 Brands |
| [types.brand.distinct] | Approved | 6.8 Brands |
| [types.brand.arith.result] | Provisional | 6.8 Brands |
| [types.brand.inner] | Provisional | 6.8 Brands |
| [types.opaque.form] | Approved | 6.9 Opaque types |
| [types.opaque.build] | Approved | 6.9 Opaque types |
| [types.opaque.spread] | Draft | 6.9 Opaque types |
| [types.opaque.pattern] | Draft | 6.9 Opaque types |
| [types.opaque.sum] | Provisional | 6.9 Opaque types |
| [types.generic.params] | Approved | 6.10 Generics |
| [types.generic.noclass] | Approved | 6.10 Generics |
| [types.generic.args.complete] | Draft | 6.10 Generics |
| [types.generic.infer] | Approved | 6.10 Generics |
| [types.generic.explicit] | Provisional | 6.10 Generics |
| [types.generic.equality] | Provisional | 6.10 Generics |
| [types.option.def] | Approved | 6.11 Option and Result |
| [types.result.def] | Approved | 6.11 Option and Result |
| [types.option.wrap] | Approved | 6.11 Option and Result |
| [types.union.form] | Approved | 6.12 Unions |
| [types.collection.kinds] | Approved | 6.13 Arrays, maps and sets |
| [types.array.literal] | Approved | 6.13 Arrays, maps and sets |
| [types.collection.items] | Draft | 6.13 Arrays, maps and sets |
| [types.array.spread] | Approved | 6.13 Arrays, maps and sets |
| [types.array.spread.count] | Provisional | 6.13 Arrays, maps and sets |
| [types.collection.empty] | Approved | 6.13 Arrays, maps and sets |
| [types.collection.empty.literal] | Provisional | 6.13 Arrays, maps and sets |
| [types.map.key] | Provisional | 6.13 Arrays, maps and sets |
| [types.map.duplicate] | Provisional | 6.13 Arrays, maps and sets |
| [types.map.order] | Provisional | 6.13 Arrays, maps and sets |
| [types.function.form] | Approved | 6.14 Function types |
| [types.function.value] | Approved | 6.14 Function types |
| [types.function.effects] | Approved | 6.14 Function types |
| [types.nonzero.form] | Approved | 6.15 Non-zero types |
| [types.nonzero.args] | Provisional | 6.15 Non-zero types |
| [types.nonzero.literal] | Provisional | 6.15 Non-zero types |
| [types.nonzero.read] | Provisional | 6.15 Non-zero types |
| [types.equality.decimal] | Provisional | 6.16 Equality and ordering |
| [types.equality.time] | Draft | 6.16 Equality and ordering |
| [types.ordering.sort] | Approved | 6.16 Equality and ordering |
| [types.equality.hook.none] | Approved | 6.16 Equality and ordering |
| [expressions.form.value] | Approved | 7.1 Expression forms |
| [expressions.form.no_index] | Approved | 7.1 Expression forms |
| [expressions.form.parentheses] | Approved | 7.1 Expression forms |
| [expressions.precedence.table] | Approved | 7.2 Operators and precedence |
| [expressions.precedence.associativity] | Approved | 7.2 Operators and precedence |
| [expressions.precedence.chained_comparison] | Approved | 7.2 Operators and precedence |
| [expressions.precedence.lambda_body] | Approved | 7.2 Operators and precedence |
| [expressions.precedence.pipe_step] | Approved | 7.2 Operators and precedence |
| [expressions.precedence.and_or] | Approved | 7.2 Operators and precedence |
| [expressions.arithmetic.operators] | Approved | 7.3 Arithmetic |
| [expressions.arithmetic.same_type] | Approved | 7.3 Arithmetic |
| [expressions.arithmetic.result_type] | Draft | 7.3 Arithmetic |
| [expressions.arithmetic.divisor] | Approved | 7.3 Arithmetic |
| [expressions.arithmetic.no_remainder] | Approved | 7.3 Arithmetic |
| [expressions.arithmetic.negate_overflow] | Draft | 7.3 Arithmetic |
| [expressions.arithmetic.float] | Provisional | 7.3 Arithmetic |
| [expressions.arithmetic.int_division] | Approved | 7.3 Arithmetic |
| [expressions.arithmetic.brand] | Approved | 7.3 Arithmetic |
| [expressions.arithmetic.brand_limits] | Draft | 7.3 Arithmetic |
| [expressions.arithmetic.brand_inner] | Draft | 7.3 Arithmetic |
| [expressions.arithmetic.nonzero] | Provisional | 7.3 Arithmetic |
| [expressions.arithmetic.strings] | Approved | 7.3 Arithmetic |
| [expressions.comparison.operators] | Approved | 7.4 Comparison and equality |
| [expressions.comparison.result] | Draft | 7.4 Comparison and equality |
| [expressions.comparison.same_type] | Draft | 7.4 Comparison and equality |
| [expressions.comparison.equality] | Approved | 7.4 Comparison and equality |
| [expressions.comparison.variants] | Draft | 7.4 Comparison and equality |
| [expressions.comparison.collections] | Provisional | 7.4 Comparison and equality |
| [expressions.comparison.functions] | Approved | 7.4 Comparison and equality |
| [expressions.comparison.function_fields] | Draft | 7.4 Comparison and equality |
| [expressions.comparison.ordering] | Approved | 7.4 Comparison and equality |
| [expressions.comparison.time_order] | Approved | 7.4 Comparison and equality |
| [expressions.comparison.duration_order] | Approved | 7.4 Comparison and equality |
| [expressions.comparison.string_order] | Provisional | 7.4 Comparison and equality |
| [expressions.comparison.nan] | Provisional | 7.4 Comparison and equality |
| [expressions.comparison.more_ordering] | Approved | 7.4 Comparison and equality |
| [expressions.logic.operators] | Approved | 7.5 Logic |
| [expressions.logic.bool] | Draft | 7.5 Logic |
| [expressions.logic.no_mixing] | Approved | 7.5 Logic |
| [expressions.logic.short_circuit] | Approved | 7.5 Logic |
| [expressions.call.positional] | Approved | 7.6 Calls |
| [expressions.call.qualified] | Approved | 7.6 Calls |
| [expressions.call.bare] | Approved | 7.6 Calls |
| [expressions.call.no_dot_call] | Approved | 7.6 Calls |
| [expressions.call.function_value] | Approved | 7.6 Calls |
| [expressions.field.record] | Approved | 7.7 Field access |
| [expressions.field.brand] | Approved | 7.7 Field access |
| [expressions.field.sum] | Provisional | 7.7 Field access |
| [expressions.pipe.steps] | Approved | 7.8 Pipes |
| [expressions.pipe.two_steps] | Approved | 7.8 Pipes |
| [expressions.pipe.placeholder] | Approved | 7.8 Pipes |
| [expressions.pipe.placeholder_outside] | Draft | 7.8 Pipes |
| [expressions.pipe.placeholder_depth] | Provisional | 7.8 Pipes |
| [expressions.pipe.head] | Approved | 7.8 Pipes |
| [expressions.interpolation.other_types] | Draft | 7.9 String interpolation |
| [expressions.function.form] | Approved | 7.10 Function values |
| [expressions.function.inferred] | Approved | 7.10 Function values |
| [expressions.function.inference_fails] | Provisional | 7.10 Function values |
| [expressions.function.capture] | Approved | 7.10 Function values |
| [expressions.function.effects] | Approved | 7.10 Function values |
| [expressions.order.pipe] | Approved | 7.11 Evaluation order |
| [expressions.order.operands] | Approved | 7.11 Evaluation order |
| [expressions.order.failure] | Approved | 7.11 Evaluation order |
| [expressions.statement.unit_call] | Approved | 7.12 Expression statements |
| [bindings.let.form] | Approved | 8.1 Let bindings |
| [bindings.let.immutable] | Approved | 8.1 Let bindings |
| [bindings.let.notype] | Approved | 8.1 Let bindings |
| [bindings.let.pattern] | Approved | 8.1 Let bindings |
| [bindings.block.value] | Approved | 8.4 Blocks |
| [bindings.block.return.last] | Approved | 8.4 Blocks |
| [bindings.block.fail] | Approved | 8.4 Blocks |
| [bindings.block.fail.type] | Draft | 8.4 Blocks |
| [bindings.block.type] | Draft | 8.4 Blocks |
| [bindings.block.uses] | Approved | 8.4 Blocks |
| [bindings.block.only] | Provisional | 8.4 Blocks |
| [bindings.block.terminator] | Approved | 8.4 Blocks |
| [bindings.block.unit] | Provisional | 8.4 Blocks |
| [bindings.block.drop] | Approved | 8.4 Blocks |
| [bindings.match.statement] | Approved | 8.4 Blocks |
| [bindings.with.statement] | Provisional | 8.4 Blocks |
| [bindings.block.empty] | Provisional | 8.4 Blocks |
| [bindings.constant.form] | Approved | 8.5 Constants |
| [bindings.constant.value] | Approved | 8.5 Constants |
| [bindings.constant.compile_time] | Approved | 8.5 Constants |
| [matching.match.expression] | Approved | 9.1 The match expression |
| [matching.match.only_branching] | Approved | 9.1 The match expression |
| [matching.match.condition] | Approved | 9.1 The match expression |
| [matching.match.scrutinee_literal] | Provisional | 9.1 The match expression |
| [matching.arm.value] | Approved | 9.2 Arms |
| [matching.arm.type] | Draft | 9.2 Arms |
| [matching.arm.order] | Draft | 9.2 Arms |
| [matching.arm.unreachable] | Approved | 9.2 Arms |
| [matching.pattern.kinds] | Approved | 9.3 Patterns |
| [matching.pattern.name] | Approved | 9.3 Patterns |
| [matching.literal.match] | Approved | 9.4 Literal and range patterns |
| [matching.literal.float] | Provisional | 9.4 Literal and range patterns |
| [matching.range.forms] | Approved | 9.4 Literal and range patterns |
| [matching.range.types] | Provisional | 9.4 Literal and range patterns |
| [matching.range.empty] | Provisional | 9.4 Literal and range patterns |
| [matching.variant.no_fields] | Approved | 9.5 Variant and record patterns |
| [matching.variant.braces] | Provisional | 9.5 Variant and record patterns |
| [matching.record.fields] | Approved | 9.5 Variant and record patterns |
| [matching.record.all_fields] | Draft | 9.5 Variant and record patterns |
| [matching.record.shorthand] | Approved | 9.5 Variant and record patterns |
| [matching.record.field_order] | Provisional | 9.5 Variant and record patterns |
| [matching.brand.pattern] | Provisional | 9.5 Variant and record patterns |
| [matching.array.forms] | Approved | 9.6 Array patterns |
| [matching.array.rest_position] | Provisional | 9.6 Array patterns |
| [matching.or.alternatives] | Approved | 9.7 Or-patterns and as |
| [matching.or.same_names] | Draft | 9.7 Or-patterns and as |
| [matching.as.binds] | Approved | 9.7 Or-patterns and as |
| [matching.as.type] | Approved | 9.7 Or-patterns and as |
| [matching.type.pattern] | Provisional | 9.7 Or-patterns and as |
| [matching.as.precedence] | Provisional | 9.7 Or-patterns and as |
| [matching.template.binds] | Approved | 9.8 String templates |
| [matching.template.separated] | Approved | 9.8 String templates |
| [matching.template.shortest] | Approved | 9.8 String templates |
| [matching.template.empty] | Provisional | 9.8 String templates |
| [matching.template.alone] | Provisional | 9.8 String templates |
| [matching.guard.form] | Approved | 9.9 Guards |
| [matching.guard.bool] | Draft | 9.9 Guards |
| [matching.guard.no_coverage] | Approved | 9.9 Guards |
| [matching.guard.effects] | Provisional | 9.9 Guards |
| [matching.coverage.complete] | Approved | 9.10 Covering every case |
| [matching.coverage.by_values] | Draft | 9.10 Covering every case |
| [matching.coverage.no_wildcard_variants] | Approved | 9.10 Covering every case |
| [matching.coverage.listed_variants] | Approved | 9.10 Covering every case |
| [matching.coverage.sole_name] | Approved | 9.10 Covering every case |
| [matching.coverage.position] | Provisional | 9.10 Covering every case |
| [matching.coverage.ignored_fields] | Approved | 9.10 Covering every case |
| [matching.coverage.wildcard_numbers] | Approved | 9.10 Covering every case |
| [matching.coverage.wildcard_other] | Provisional | 9.10 Covering every case |
| [matching.coverage.int] | Approved | 9.10 Covering every case |
| [matching.coverage.int_bounds] | Draft | 9.10 Covering every case |
| [matching.coverage.decimal] | Draft | 9.10 Covering every case |
| [matching.coverage.arrays] | Draft | 9.10 Covering every case |
| [matching.coverage.unions] | Approved | 9.10 Covering every case |
| [matching.coverage.type_pattern] | Provisional | 9.10 Covering every case |
| [matching.coverage.final_states] | Approved | 9.10 Covering every case |
| [matching.several.form] | Approved | 9.11 Several values |
| [matching.several.count] | Approved | 9.11 Several values |
| [matching.several.or_rows] | Provisional | 9.11 Several values |
| [matching.let.definition] | Draft | 9.12 Patterns in let |
| [functions.declaration.form] | Approved | 10.1 Declarations |
| [functions.declaration.annotated] | Approved | 10.1 Declarations |
| [functions.declaration.no_overloading] | Approved | 10.1 Declarations |
| [functions.declaration.nested] | Provisional | 10.1 Declarations |
| [functions.lines.position] | Approved | 10.2 The needs and fails lines |
| [functions.lines.only_when_needed] | Approved | 10.2 The needs and fails lines |
| [functions.lines.order_in_line] | Provisional | 10.2 The needs and fails lines |
| [functions.namespace.declare] | Approved | 10.3 Type namespaces |
| [functions.namespace.parameters] | Approved | 10.3 Type namespaces |
| [functions.namespace.owner_module] | Provisional | 10.3 Type namespaces |
| [functions.namespace.other_kinds] | Provisional | 10.3 Type namespaces |
| [functions.parameter.form] | Approved | 10.4 Parameters |
| [functions.parameter.required] | Approved | 10.4 Parameters |
| [functions.parameter.no_patterns] | Approved | 10.4 Parameters |
| [functions.body.block] | Approved | 10.6 Body and return |
| [functions.body.unit] | Approved | 10.6 Body and return |
| [functions.body.return_type] | Draft | 10.6 Body and return |
| [functions.recursion.allowed] | Approved | 10.7 Recursion and tail calls |
| [functions.recursion.stack] | Approved | 10.7 Recursion and tail calls |
| [functions.tail.guaranteed] | Approved | 10.7 Recursion and tail calls |
| [functions.tail.position] | Draft | 10.7 Recursion and tail calls |
| [functions.tail.marked] | Provisional | 10.7 Recursion and tail calls |
| [functions.tail.else] | Provisional | 10.7 Recursion and tail calls |
| [functions.tail.pipe] | Provisional | 10.7 Recursion and tail calls |
| [functions.tail.handlers] | Provisional | 10.7 Recursion and tail calls |
| [functions.tail.function_values] | Provisional | 10.7 Recursion and tail calls |
| [capabilities.capability.operations] | Approved | 11.1 Capabilities |
| [capabilities.capability.sources] | Approved | 11.1 Capabilities |
| [capabilities.effect.form] | Approved | 11.2 Effect declarations |
| [capabilities.effect.operation] | Approved | 11.2 Effect declarations |
| [capabilities.effect.signature] | Draft | 11.2 Effect declarations |
| [capabilities.effect.fails] | Approved | 11.2 Effect declarations |
| [capabilities.effect.only_failures] | Approved | 11.2 Effect declarations |
| [capabilities.operation.generic] | Provisional | 11.2 Effect declarations |
| [capabilities.effect.generic] | Provisional | 11.2 Effect declarations |
| [capabilities.needs.complete] | Approved | 11.3 Needing and calling capabilities |
| [capabilities.needs.used] | Approved | 11.3 Needing and calling capabilities |
| [capabilities.needs.transitive] | Approved | 11.3 Needing and calling capabilities |
| [capabilities.call.qualified] | Approved | 11.3 Needing and calling capabilities |
| [capabilities.call.waits] | Approved | 11.3 Needing and calling capabilities |
| [capabilities.tag.purpose] | Approved | 11.4 Tagged capabilities |
| [capabilities.tag.form] | Approved | 11.4 Tagged capabilities |
| [capabilities.tag.listed] | Approved | 11.4 Tagged capabilities |
| [capabilities.tag.declare] | Approved | 11.4 Tagged capabilities |
| [capabilities.tag.install] | Approved | 11.4 Tagged capabilities |
| [capabilities.tag.one_per_with] | Provisional | 11.4 Tagged capabilities |
| [capabilities.tag.mixed] | Provisional | 11.4 Tagged capabilities |
| [capabilities.handler.form] | Approved | Declaration |
| [capabilities.handler.body_order] | Approved | Declaration |
| [capabilities.handler.setup] | Approved | Declaration |
| [capabilities.handler.setup_statements] | Provisional | Declaration |
| [capabilities.handler.needs] | Approved | Declaration |
| [capabilities.handler.not_self] | Approved | Declaration |
| [capabilities.handler.fails] | Approved | Declaration |
| [capabilities.handler.stateless] | Approved | Declaration |
| [capabilities.handler.machine_start] | Approved | Declaration |
| [capabilities.handler.machine_in_setup] | Provisional | Declaration |
| [capabilities.handler.complete] | Draft | Operations |
| [capabilities.handler.operation_types] | Approved | Operations |
| [capabilities.handler.operation_arity] | Draft | Operations |
| [capabilities.handler.parameter_names] | Provisional | Operations |
| [capabilities.handler.operation_body] | Draft | Operations |
| [capabilities.handler.operation_fails] | Approved | Operations |
| [capabilities.handler.returns_once] | Approved | Operations |
| [capabilities.cleanup.runs] | Approved | Cleanup |
| [capabilities.cleanup.needs] | Approved | Cleanup |
| [capabilities.cleanup.no_fail] | Approved | Cleanup |
| [capabilities.cleanup.unit] | Draft | Cleanup |
| [capabilities.cleanup.only_handlers] | Approved | Cleanup |
| [capabilities.cleanup.setup_failed] | Provisional | Cleanup |
| [capabilities.cleanup.order] | Provisional | Cleanup |
| [capabilities.cleanup.defect] | Provisional | Cleanup |
| [capabilities.with.statement] | Approved | 11.6 Putting handlers in place |
| [capabilities.with.block] | Approved | 11.6 Putting handlers in place |
| [capabilities.with.statement_cleanup] | Draft | 11.6 Putting handlers in place |
| [capabilities.with.setup] | Draft | 11.6 Putting handlers in place |
| [capabilities.with.region] | Approved | 11.6 Putting handlers in place |
| [capabilities.with.provides] | Approved | 11.6 Putting handlers in place |
| [capabilities.with.handler_needs] | Draft | 11.6 Putting handlers in place |
| [capabilities.with.fails] | Approved | 11.6 Putting handlers in place |
| [capabilities.with.fails_form] | Provisional | 11.6 Putting handlers in place |
| [capabilities.with.same_capability] | Provisional | 11.6 Putting handlers in place |
| [capabilities.with.block_value] | Provisional | 11.6 Putting handlers in place |
| [capabilities.with.placement] | Provisional | 11.6 Putting handlers in place |
| [capabilities.with.unused] | Provisional | 11.6 Putting handlers in place |
| [capabilities.group.form] | Approved | 11.6a Handler groups |
| [capabilities.group.not_empty] | Provisional | 11.6a Handler groups |
| [capabilities.group.install] | Approved | 11.6a Handler groups |
| [capabilities.group.try] | Approved | 11.6a Handler groups |
| [capabilities.group.needs] | Approved | 11.6a Handler groups |
| [capabilities.lambda.receiver] | Draft | 11.7 Function values and handlers |
| [capabilities.lambda.escape] | Approved | 11.7 Function values and handlers |
| [capabilities.lambda.tasks] | Approved | 11.7 Function values and handlers |
| [capabilities.lambda.escape_check] | Approved | 11.7 Function values and handlers |
| [capabilities.main.fakes] | Approved | 11.8 Entry point and host handlers |
| [failures.outcome.failure] | Approved | 12.1 Outcomes |
| [failures.outcome.absence] | Approved | 12.1 Outcomes |
| [failures.outcome.defect] | Approved | 12.1 Outcomes |
| [failures.type.sum] | Approved | 12.2 Failure types |
| [failures.type.only_sum] | Approved | 12.2 Failure types |
| [failures.type.role] | Approved | 12.2 Failure types |
| [failures.fails.complete] | Approved | 12.3 Fails lines |
| [failures.fails.used] | Provisional | 12.3 Fails lines |
| [failures.fails.no_union] | Approved | 12.3 Fails lines |
| [failures.fail.form] | Approved | 12.4 Failing |
| [failures.fail.never] | Approved | 12.4 Failing |
| [failures.fail.unreachable] | Provisional | 12.4 Failing |
| [failures.try.marked] | Approved | 12.5 Marking calls with try |
| [failures.try.can_fail] | Approved | 12.5 Marking calls with try |
| [failures.try.passes_on] | Approved | 12.5 Marking calls with try |
| [failures.try.one_call] | Approved | 12.5 Marking calls with try |
| [failures.keyword.scope] | Approved | 12.5 Marking calls with try |
| [failures.try.one_per_statement] | Approved | 12.5 Marking calls with try |
| [failures.try.pipe] | Approved | 12.5 Marking calls with try |
| [failures.try.extra] | Provisional | 12.5 Marking calls with try |
| [failures.try.precedence] | Approved | 12.5 Marking calls with try |
| [failures.try.else] | Approved | 12.5 Marking calls with try |
| [failures.handle.only_catch] | Approved | 12.6 Handling with catch |
| [failures.catch.result] | Approved | 12.6 Handling with catch |
| [failures.catch.all] | Approved | 12.6 Handling with catch |
| [failures.catch.error_type] | Draft | 12.6 Handling with catch |
| [failures.catch.some] | Approved | 12.6 Handling with catch |
| [failures.catch.rest] | Approved | 12.6 Handling with catch |
| [failures.catch.block] | Approved | 12.6 Handling with catch |
| [failures.catch.unknown] | Provisional | 12.6 Handling with catch |
| [failures.catch.nothing] | Provisional | 12.6 Handling with catch |
| [failures.result.data] | Approved | 12.6 Handling with catch |
| [failures.union.where] | Approved | 12.7 Unions |
| [failures.union.members] | Approved | 12.7 Unions |
| [failures.union.identity] | Provisional | 12.7 Unions |
| [failures.union.fail] | Provisional | 12.7 Unions |
| [failures.refail.form] | Approved | 12.8 Failing again |
| [failures.generic.param] | Approved | 12.9 Generic failures |
| [failures.generic.fill] | Approved | 12.9 Generic failures |
| [failures.generic.union] | Provisional | 12.9 Generic failures |
| [failures.generic.report] | Provisional | 12.9 Generic failures |
| [failures.lambda.no_fail] | Approved | 12.10 Function values and failures |
| [failures.lambda.receiver] | Approved | 12.10 Function values and failures |
| [failures.lambda.user_functions] | Approved | 12.10 Function values and failures |
| [failures.elsewhere.none] | Approved | 12.11 Code that runs elsewhere |
| [failures.elsewhere.machine] | Approved | 12.11 Code that runs elsewhere |
| [failures.elsewhere.cleanup] | Approved | 12.11 Code that runs elsewhere |
| [failures.defect.list] | Provisional | 12.12 Defects |
| [failures.builtin.types] | Approved | 12.13 Built-in failure types |
| [failures.builtin.timed_out] | Approved | 12.13 Built-in failure types |
| [failures.builtin.temporal] | Approved | 12.13 Built-in failure types |
| [machines.decl.form] | Approved | 13.1 Declaration |
| [machines.decl.context_type] | Approved | 13.1 Declaration |
| [machines.decl.rejection_type] | Draft | 13.1 Declaration |
| [machines.decl.event_type] | Provisional | 13.1 Declaration |
| [machines.decl.generic] | Provisional | 13.1 Declaration |
| [machines.decl.needs] | Approved | 13.1 Declaration |
| [machines.decl.needs_exact] | Draft | 13.1 Declaration |
| [machines.decl.no_fails] | Draft | 13.1 Declaration |
| [machines.initial.returns] | Approved | 13.2 Context and initial |
| [machines.initial.pure] | Approved | 13.2 Context and initial |
| [machines.initial.omitted] | Approved | 13.2 Context and initial |
| [machines.initial.required] | Approved | 13.2 Context and initial |
| [machines.initial.context_required] | Draft | 13.2 Context and initial |
| [machines.initial.unit] | Provisional | 13.2 Context and initial |
| [machines.context.read] | Approved | 13.2 Context and initial |
| [machines.context.not_in_initial] | Draft | 13.2 Context and initial |
| [machines.state.block] | Approved | 13.3 States |
| [machines.state.start] | Approved | 13.3 States |
| [machines.state.start_one] | Draft | 13.3 States |
| [machines.state.fields] | Approved | 13.3 States |
| [machines.state.final] | Approved | 13.3 States |
| [machines.state.final_optional] | Approved | 13.3 States |
| [machines.state.unique] | Draft | 13.3 States |
| [machines.state.unreachable] | Provisional | 13.3 States |
| [machines.state.item_order] | Provisional | 13.3 States |
| [machines.on.form] | Approved | 13.4 Handling events |
| [machines.on.when] | Approved | 13.4 Handling events |
| [machines.on.order] | Approved | 13.4 Handling events |
| [machines.on.cover] | Approved | 13.4 Handling events |
| [machines.on.explicit] | Approved | 13.4 Handling events |
| [machines.on.no_shadow] | Draft | 13.4 Handling events |
| [machines.on.unreachable] | Provisional | 13.4 Handling events |
| [machines.on.one_at_a_time] | Approved | 13.4 Handling events |
| [machines.target.enter] | Approved | 13.5 Outcomes: targets, stay, set and reject |
| [machines.target.fields] | Draft | 13.5 Outcomes: targets, stay, set and reject |
| [machines.target.reenter] | Approved | 13.5 Outcomes: targets, stay, set and reject |
| [machines.target.expression] | Approved | 13.5 Outcomes: targets, stay, set and reject |
| [machines.target.type] | Provisional | 13.5 Outcomes: targets, stay, set and reject |
| [machines.outcome.match] | Provisional | 13.5 Outcomes: targets, stay, set and reject |
| [machines.stay.keeps] | Approved | 13.5 Outcomes: targets, stay, set and reject |
| [machines.stay.timers] | Approved | 13.5 Outcomes: targets, stay, set and reject |
| [machines.outcome.stay_after_result] | Provisional | 13.5 Outcomes: targets, stay, set and reject |
| [machines.set.form] | Approved | 13.5 Outcomes: targets, stay, set and reject |
| [machines.set.fields] | Draft | 13.5 Outcomes: targets, stay, set and reject |
| [machines.reject.form] | Approved | 13.5 Outcomes: targets, stay, set and reject |
| [machines.reject.no_set] | Draft | 13.5 Outcomes: targets, stay, set and reject |
| [machines.reject.type] | Draft | 13.5 Outcomes: targets, stay, set and reject |
| [machines.reject.who_sees] | Approved | 13.5 Outcomes: targets, stay, set and reject |
| [machines.reject.events_only] | Draft | 13.5 Outcomes: targets, stay, set and reject |
| [machines.transition.pure] | Approved | 13.6 Transitions are pure |
| [machines.transition.no_fail] | Approved | 13.6 Transitions are pure |
| [machines.work.start] | Approved | 13.7 Work |
| [machines.work.capability] | Approved | 13.7 Work |
| [machines.work.catch] | Approved | 13.7 Work |
| [machines.work.arms] | Approved | 13.7 Work |
| [machines.work.only_effects] | Approved | 13.7 Work |
| [machines.work.handlers] | Approved | 13.7 Work |
| [machines.work.catch_kinds] | Provisional | 13.7 Work |
| [machines.work.count] | Provisional | 13.7 Work |
| [machines.work.cant_fail] | Provisional | 13.7 Work |
| [machines.work.machines] | Provisional | 13.7 Work |
| [machines.work.ordering] | Provisional | 13.7 Work |
| [machines.after.start] | Approved | 13.8 Timers |
| [machines.after.duration] | Approved | 13.8 Timers |
| [machines.after.clock] | Approved | 13.8 Timers |
| [machines.after.steady] | Approved | 13.8 Timers |
| [machines.after.several] | Approved | 13.8 Timers |
| [machines.after.fixed_time] | Approved | 13.8 Timers |
| [machines.after.same_moment] | Provisional | 13.8 Timers |
| [machines.after.not_positive] | Provisional | 13.8 Timers |
| [machines.leave.cancel] | Approved | 13.9 Leaving a state |
| [machines.leave.reenter] | Approved | 13.9 Leaving a state |
| [machines.capability.name] | Approved | 13.11 The machine capability |
| [machines.capability.needs] | Approved | 13.11 The machine capability |
| [machines.capability.run] | Approved | 13.11 The machine capability |
| [machines.capability.run_forms] | Draft | 13.11 The machine capability |
| [machines.capability.run_needs] | Draft | 13.11 The machine capability |
| [machines.capability.region_end] | Draft | 13.11 The machine capability |
| [machines.capability.fake] | Approved | 13.11 The machine capability |
| [machines.capability.fake_form] | Open | 13.11 The machine capability |
| [machines.capability.other_region] | Provisional | 13.11 The machine capability |
| [machines.start] | Approved | 13.12 start, send, wait, snapshot and done |
| [machines.send] | Approved | 13.12 start, send, wait, snapshot and done |
| [machines.wait_event] | Approved | 13.12 start, send, wait, snapshot and done |
| [machines.wait_event.rejection] | Approved | 13.12 start, send, wait, snapshot and done |
| [machines.wait_event.never] | Draft | 13.12 start, send, wait, snapshot and done |
| [machines.snapshot.call] | Approved | 13.12 start, send, wait, snapshot and done |
| [machines.ops.ended] | Approved | 13.12 start, send, wait, snapshot and done |
| [machines.ops.final_queued] | Provisional | 13.12 start, send, wait, snapshot and done |
| [machines.done] | Approved | 13.12 start, send, wait, snapshot and done |
| [machines.done.final_required] | Approved | 13.12 start, send, wait, snapshot and done |
| [machines.done.no_fail] | Approved | 13.12 start, send, wait, snapshot and done |
| [machines.done.type] | Provisional | 13.12 start, send, wait, snapshot and done |
| [machines.done.already_ended] | Provisional | 13.12 start, send, wait, snapshot and done |
| [machines.address.value] | Approved | 13.13 Address and Snapshot |
| [machines.address.equality] | Provisional | 13.13 Address and Snapshot |
| [machines.snapshot.form] | Approved | 13.13 Address and Snapshot |
| [machines.snapshot.copy] | Approved | 13.13 Address and Snapshot |
| [machines.end.when] | Approved | 13.14 Ending and MachineEnded |
| [machines.background] | Approved | 13.15 Background work |
| [tasks.capability.needs] | Approved | 14.1 The Tasks capability |
| [tasks.capability.operations] | Approved | 14.1 The Tasks capability |
| [tasks.capability.replace] | Approved | 14.1 The Tasks capability |
| [tasks.capability.handler_form] | Open | 14.1 The Tasks capability |
| [tasks.signature.exact] | Provisional | 14.1 The Tasks capability |
| [tasks.all.form] | Approved | 14.2 Tasks.all |
| [tasks.all.order] | Approved | 14.2 Tasks.all |
| [tasks.first.form] | Approved | 14.3 Tasks.first |
| [tasks.first.result] | Approved | 14.3 Tasks.first |
| [tasks.first.all_fail] | Approved | 14.3 Tasks.first |
| [tasks.first.error_order] | Provisional | 14.3 Tasks.first |
| [tasks.first.empty] | Provisional | 14.3 Tasks.first |
| [tasks.within.form] | Approved | 14.4 Tasks.within and TimedOut |
| [tasks.within.caller] | Approved | 14.4 Tasks.within and TimedOut |
| [tasks.within.limit_field] | Draft | 14.4 Tasks.within and TimedOut |
| [tasks.within.stop_point] | Draft | 14.4 Tasks.within and TimedOut |
| [tasks.within.late_value] | Provisional | 14.4 Tasks.within and TimedOut |
| [tasks.within.clock] | Approved | 14.4 Tasks.within and TimedOut |
| [tasks.limit.required] | Approved | 14.5 The limit |
| [tasks.limit.type] | Open | 14.5 The limit |
| [tasks.limit.below_one] | Provisional | 14.5 The limit |
| [tasks.scope.own] | Approved | 14.6 Structure |
| [tasks.scope.no_outlive] | Approved | 14.6 Structure |
| [tasks.scope.no_handles] | Approved | 14.6 Structure |
| [tasks.fail.call_unmarked] | Approved | 14.7 Tasks can't fail |
| [tasks.capture] | Approved | 14.8 Capture, memory and sharing |
| [tasks.memory.separate] | Approved | 14.8 Capture, memory and sharing |
| [tasks.share.machines] | Approved | 14.8 Capture, memory and sharing |
| [tasks.parallel] | Approved | 14.9 Waiting and parallelism |
| [tasks.cancel.scope] | Approved | 14.10 Cancellation |
| [tasks.cancel.stop] | Approved | 14.10 Cancellation |
| [tasks.cancel.cleanup] | Approved | 14.10 Cancellation |
| [tasks.cancel.no_form] | Draft | 14.10 Cancellation |
| [tasks.cancel.outside] | Approved | 14.10 Cancellation |
| [memory.value.semantics] | Approved | 15.1 Values |
| [memory.value.mutable] | Approved | 15.1 Values |
| [memory.alloc.none] | Approved | 15.2 Allocation and scopes |
| [memory.alloc.model] | Approved | 15.2 Allocation and scopes |
| [memory.scope.free] | Approved | 15.2 Allocation and scopes |
| [memory.scope.return] | Approved | 15.2 Allocation and scopes |
| [memory.scope.lifetime] | Approved | 15.2 Allocation and scopes |
| [memory.scope.extent] | Provisional | 15.2 Allocation and scopes |
| [memory.scope.captured] | Provisional | 15.2 Allocation and scopes |
| [memory.reuse.in_place] | Approved | 15.3 Reuse and copies |
| [memory.copy.invisible] | Approved | 15.3 Reuse and copies |
| [memory.copy.cost] | Open | 15.3 Reuse and copies |
| [memory.machine.region] | Approved | 15.4 Machine memory |
| [memory.machine.transition] | Approved | 15.4 Machine memory |
| [memory.machine.copy] | Approved | 15.4 Machine memory |
| [memory.machine.count] | Approved | 15.4 Machine memory |
| [memory.machine.free] | Provisional | 15.4 Machine memory |
| [memory.eval.statements] | Draft | 15.7 Evaluation |
| [memory.defect.definition] | Approved | 15.8 Defects |
| [memory.defect.unhandled] | Approved | 15.8 Defects |
| [memory.defect.overflow] | Approved | 15.8 Defects |
| [memory.defect.memory] | Approved | 15.8 Defects |
| [memory.defect.proven] | Provisional | 15.8 Defects |
| [memory.defect.report] | Open | 15.8 Defects |
| [memory.defect.explicit] | Provisional | 15.8 Defects |
| [host.reach.capability] | Approved | 16.1 What the host provides |
| [host.reach.foreign] | Approved | 16.1 What the host provides |
| [host.target] | Approved | 16.1 What the host provides |
| [host.capability.names] | Provisional | 16.1 What the host provides |
| [host.capability.module] | Provisional | 16.1 What the host provides |
| [host.clock.capability] | Approved | 16.1 What the host provides |
| [host.clock.now] | Approved | 16.1 What the host provides |
| [host.clock.zone] | Approved | 16.1 What the host provides |
| [host.clock.wait] | Approved | 16.1 What the host provides |
| [host.clock.steady] | Approved | 16.1 What the host provides |
| [host.clock.exact_duration] | Draft | 16.1 What the host provides |
| [host.clock.not_positive] | Provisional | 16.1 What the host provides |
| [host.wasm] | Provisional | 16.1 What the host provides |
| [host.entry.main] | Approved | 16.2 Entry point |
| [host.entry.real_handlers] | Approved | 16.2 Entry point |
| [host.entry.exit_code] | Provisional | 16.2 Entry point |
| [host.entry.signature] | Approved | 16.2 Entry point |
| [host.entry.count] | Provisional | 16.2 Entry point |
| [host.entry.handler_names] | Approved | 16.2 Entry point |
| [host.entry.args] | Approved | 16.2 Entry point |
| [host.entry.server] | Approved | 16.2 Entry point |
| [host.entry.server_main] | Provisional | 16.2 Entry point |
| [host.entry.schedule] | Approved | 16.2 Entry point |
| [host.entry.requests] | Approved | 16.2 Entry point |
| [host.defect.request] | Approved | 16.3 Defects at the host boundary |
| [host.defect.response] | Open | 16.3 Defects at the host boundary |
| [host.run.stalled] | Provisional | 16.3 Defects at the host boundary |
| [host.boundary.validation] | Open | 16.5 Data at the boundary |
| [host.boundary.formats] | Provisional | 16.5 Data at the boundary |
| [host.cancel.signal] | Open | 16.6 Cancellation from outside |
| [prelude.contents] | Provisional | 17.1 Contents and conventions |
| [prelude.no_import] | Approved | 17.1 Contents and conventions |
| [prelude.name_clash] | Provisional | 17.1 Contents and conventions |
| [prelude.library.namespace] | Provisional | Conventions |
| [prelude.library.tables] | Provisional | Conventions |
| [prelude.library.tiers] | Provisional | Conventions |
| [prelude.library.function_values] | Provisional | Conventions |
| [prelude.library.eager] | Provisional | Conventions |
| [prelude.library.out_of_range] | Provisional | Conventions |
| [prelude.number.convert] | Provisional | Conventions |
| [prelude.number.text] | Provisional | Conventions |
| [prelude.number.aggregate] | Provisional | Conventions |
| [prelude.number.clamp] | Provisional | Conventions |
| [prelude.bool.parse] | Provisional | 17.2 Bool |
| [prelude.int.remainder_divisor] | Provisional | 17.3 Int |
| [prelude.int.parse] | Provisional | 17.3 Int |
| [prelude.int.radix] | Provisional | 17.3 Int |
| [prelude.int.division] | Provisional | 17.3 Int |
| [prelude.int.defects] | Provisional | 17.3 Int |
| [prelude.int.bits] | Provisional | 17.3 Int |
| [prelude.int.checked] | Provisional | 17.3 Int |
| [prelude.int.gcd] | Provisional | 17.3 Int |
| [prelude.int.empty] | Provisional | 17.3 Int |
| [prelude.float.ieee] | Provisional | 17.4 Float |
| [prelude.float.text] | Provisional | 17.4 Float |
| [prelude.float.to_fixed] | Provisional | 17.4 Float |
| [prelude.float.round] | Provisional | 17.4 Float |
| [prelude.float.compare] | Provisional | 17.4 Float |
| [prelude.float.convert] | Provisional | 17.4 Float |
| [prelude.float.aggregate] | Provisional | 17.4 Float |
| [prelude.decimal.text] | Provisional | 17.5 Decimal |
| [prelude.decimal.round] | Provisional | 17.5 Decimal |
| [prelude.decimal.compare] | Provisional | 17.5 Decimal |
| [prelude.decimal.convert] | Provisional | 17.5 Decimal |
| [prelude.decimal.scale] | Provisional | 17.5 Decimal |
| [prelude.decimal.power] | Provisional | 17.5 Decimal |
| [prelude.decimal.empty] | Provisional | 17.5 Decimal |
| [prelude.string.functions] | Provisional | 17.6 String |
| [prelude.string.code_points] | Provisional | 17.6 String |
| [prelude.string.character] | Provisional | 17.6 String |
| [prelude.string.scalar] | Provisional | 17.6 String |
| [prelude.string.order] | Provisional | 17.6 String |
| [prelude.string.case] | Provisional | 17.6 String |
| [prelude.string.ranges] | Provisional | 17.6 String |
| [prelude.string.empty_part] | Provisional | 17.6 String |
| [prelude.string.split] | Provisional | 17.6 String |
| [prelude.string.white_space] | Provisional | 17.6 String |
| [prelude.string.classes] | Provisional | 17.6 String |
| [prelude.string.pad] | Provisional | 17.6 String |
| [prelude.string.unicode] | Provisional | 17.6 String |
| [prelude.option.functions] | Provisional | 17.7 Option |
| [prelude.option.no_expect] | Provisional | 17.7 Option |
| [prelude.option.all] | Provisional | 17.7 Option |
| [prelude.result.all] | Provisional | 17.8 Result |
| [prelude.result.or_fail] | Provisional | 17.8 Result |
| [prelude.result.partition] | Provisional | 17.8 Result |
| [prelude.array.get_signature] | Provisional | Order |
| [prelude.array.empty] | Provisional | Order |
| [prelude.array.map] | Provisional | Order |
| [prelude.array.reduce] | Approved | Order |
| [prelude.array.signatures] | Provisional | Order |
| [prelude.array.functions] | Provisional | Order |
| [prelude.array.index] | Provisional | Order |
| [prelude.array.clamp] | Provisional | Order |
| [prelude.array.range] | Provisional | Order |
| [prelude.array.unfold] | Provisional | Order |
| [prelude.array.reduce_order] | Provisional | Order |
| [prelude.array.each] | Provisional | Order |
| [prelude.array.equality] | Provisional | Order |
| [prelude.array.groups] | Provisional | Order |
| [prelude.array.keys] | Provisional | Order |
| [prelude.array.sort] | Provisional | Order |
| [prelude.array.sort_by] | Provisional | Order |
| [prelude.array.extremes] | Provisional | Order |
| [prelude.map.empty] | Provisional | 17.10 Map |
| [prelude.map.functions] | Provisional | 17.10 Map |
| [prelude.map.order] | Provisional | 17.10 Map |
| [prelude.map.update] | Provisional | 17.10 Map |
| [prelude.map.merge] | Provisional | 17.10 Map |
| [prelude.set.functions] | Provisional | 17.11 Set |
| [prelude.set.order] | Provisional | 17.11 Set |
| [prelude.ordering.type] | Provisional | 17.12 Ordering and result records |
| [prelude.ordering.compare] | Provisional | 17.12 Ordering and result records |
| [prelude.ordering.compare_functions] | Provisional | 17.12 Ordering and result records |
| [prelude.records.tuples] | Provisional | 17.12 Ordering and result records |
| [prelude.nonzero.signature] | Provisional | 17.13 NonZero |
| [prelude.nonzero.value] | Provisional | 17.13 NonZero |
| [prelude.time.temporal] | Approved | Model |
| [prelude.time.types] | Approved | Model |
| [prelude.time.iso_calendar] | Approved | Model |
| [prelude.time.names] | Approved | Model |
| [prelude.time.fields] | Approved | Model |
| [prelude.time.range] | Approved | Model |
| [prelude.time.defect] | Approved | Model |
| [prelude.time.no_options] | Approved | Fixed options |
| [prelude.time.constrain] | Approved | Fixed options |
| [prelude.time.compatible] | Approved | Fixed options |
| [prelude.time.from] | Approved | Text |
| [prelude.time.text] | Approved | Text |
| [prelude.time_zone.from] | Approved | Time zones |
| [prelude.time_zone.rules] | Approved | Time zones |
| [prelude.time_zone.offset] | Draft | Time zones |
| [prelude.time_zone.id] | Draft | Time zones |
| [prelude.duration.units] | Approved | Durations |
| [prelude.duration.add] | Approved | Durations |
| [prelude.duration.fields] | Approved | Durations |
| [prelude.duration.more] | Draft | Durations |
| [prelude.date.operations] | Approved | Dates |
| [prelude.date.add] | Approved | Dates |
| [prelude.date.until] | Approved | Dates |
| [prelude.date.to_zoned] | Approved | Dates |
| [prelude.date.fields] | Approved | Dates |
| [prelude.date.more_fields] | Draft | Dates |
| [prelude.date.more] | Draft | Dates |
| [prelude.time_of_day.fields] | Approved | Times |
| [prelude.time_of_day.operations] | Draft | Times |
| [prelude.date_time.operations] | Approved | Date and time |
| [prelude.date_time.fields] | Approved | Date and time |
| [prelude.date_time.more] | Draft | Date and time |
| [prelude.zoned.operations] | Approved | Zoned date and time |
| [prelude.zoned.add] | Approved | Zoned date and time |
| [prelude.zoned.with_time_zone] | Approved | Zoned date and time |
| [prelude.zoned.start_of_day] | Approved | Zoned date and time |
| [prelude.zoned.from] | Approved | Zoned date and time |
| [prelude.zoned.fields] | Approved | Zoned date and time |
| [prelude.zoned.more] | Draft | Zoned date and time |
| [prelude.instant.operations] | Approved | Instants |
| [prelude.instant.add] | Approved | Instants |
| [prelude.instant.until] | Approved | Instants |
| [prelude.instant.more] | Draft | Instants |
| [prelude.year_month.operations] | Draft | Years and months, months and days |
| [prelude.month_day.operations] | Draft | Years and months, months and days |
| [prelude.time.later] | Draft | Later |
| [prelude.time.compare] | Provisional | Compare functions |
| [prelude.exit_code] | Provisional | 17.15 ExitCode |
| [prelude.exit_code.functions] | Provisional | 17.15 ExitCode |
| [prelude.machine.type] | Approved | 17.16 Machines, snapshots, addresses and tasks |
| [prelude.machine_values.functions] | Provisional | 17.16 Machines, snapshots, addresses and tasks |
| [prelude.tasks.operations] | Approved | 17.16 Machines, snapshots, addresses and tasks |
| [prelude.build.module] | Approved | 17.17 Build types |
| [prelude.build.types] | Approved | 17.17 Build types |
| [host.test.principles] | Approved | 18.1 Principles and kinds |
| [host.test.kinds] | Approved | 18.1 Principles and kinds |
| [host.test.form] | Approved | 18.2 Test files and forms |
| [host.test.integration] | Approved | 18.2 Test files and forms |
| [host.test.forms] | Approved | 18.2 Test files and forms |
| [host.test.real_handlers] | Approved | 18.2 Test files and forms |
| [host.test.check_required] | Approved | 18.3 Checks |
| [host.test.no_match] | Approved | 18.3 Checks |
| [host.test.checks] | Approved | 18.3 Checks |
| [host.test.no_bool_check] | Approved | 18.3 Checks |
| [host.test.failure_scope] | Approved | 18.3 Checks |
| [host.test.any_failure] | Approved | 18.3 Checks |
| [host.test.fakes_replace] | Approved | 18.4 Fakes |
| [host.test.fakes] | Approved | 18.4 Fakes |
| [host.test.outcomes] | Approved | 18.4 Fakes |
| [host.test.fake_clock] | Approved | 18.4 Fakes |
| [host.test.fake_clock_form] | Approved | 18.4 Fakes |
| [host.test.suite] | Approved | 18.5 Suites |
| [host.test.check_placement] | Provisional | 18.5 Suites |
| [host.test.suite_parameters] | Provisional | 18.5 Suites |
| [host.test.check_suite] | Approved | 18.5 Suites |
| [host.test.machines] | Approved | 18.6 Machines |
| [host.test.settle] | Approved | 18.6 Machines |
| [host.test.property] | Approved | 18.7 Property tests |
| [host.test.generation] | Approved | 18.7 Property tests |
| [host.test.property_runs] | Approved | 18.7 Property tests |
| [host.test.run] | Approved | 18.8 Running tests and reports |
| [host.test.run_options] | Approved | 18.8 Running tests and reports |
| [host.test.report] | Approved | 18.8 Running tests and reports |
| [host.test.expect_failure] | Provisional | 18.9 Standard checks |
| [host.test.expect_api] | Provisional | 18.9 Standard checks |
| [host.test.expect_ordered] | Provisional | 18.9 Standard checks |
| [library.standard.modules] | Provisional | 19.1 Standard modules and host capabilities |
| [library.standard.conventions] | Provisional | 19.1 Standard modules and host capabilities |
| [host.module.contents] | Provisional | 19.1 Standard modules and host capabilities |
| [host.native.handlers] | Provisional | 19.1 Standard modules and host capabilities |
| [host.fake.handlers] | Provisional | 19.1 Standard modules and host capabilities |
| [host.operation.generic] | Provisional | 19.1 Standard modules and host capabilities |
| [host.text.invalid_utf8] | Provisional | 19.1 Standard modules and host capabilities |
| [host.console.operations] | Provisional | 19.2 Console |
| [host.console.no_fail] | Provisional | 19.2 Console |
| [host.console.read_line] | Provisional | 19.2 Console |
| [host.console.fake] | Provisional | 19.2 Console |
| [host.args.operations] | Provisional | 19.3 Args and Env |
| [host.env.operations] | Provisional | 19.3 Args and Env |
| [host.env.no_set] | Provisional | 19.3 Args and Env |
| [host.args.fake] | Provisional | 19.3 Args and Env |
| [host.fs.operations] | Provisional | 19.4 Fs |
| [host.fs.paths] | Provisional | 19.4 Fs |
| [host.fs.text] | Provisional | 19.4 Fs |
| [host.fs.lines] | Provisional | 19.4 Fs |
| [host.fs.write_handles] | Provisional | 19.4 Fs |
| [host.fs.handles] | Provisional | 19.4 Fs |
| [host.fs.info] | Provisional | 19.4 Fs |
| [host.fs.directories] | Provisional | 19.4 Fs |
| [host.fs.fake] | Provisional | 19.4 Fs |
| [host.http.module] | Provisional | 19.5 Http |
| [host.http.operations] | Provisional | 19.5 Http |
| [host.http.status] | Provisional | 19.5 Http |
| [host.http.headers] | Provisional | 19.5 Http |
| [host.http.request] | Provisional | 19.5 Http |
| [host.http.client] | Provisional | 19.5 Http |
| [host.http.time_limit] | Provisional | 19.5 Http |
| [host.http.serve] | Provisional | 19.5 Http |
| [host.http.url] | Provisional | 19.5 Http |
| [host.http.fake] | Provisional | 19.5 Http |
| [host.net.purpose] | Provisional | 19.6 Net and Bytes |
| [host.net.operations] | Provisional | 19.6 Net and Bytes |
| [host.net.handles] | Provisional | 19.6 Net and Bytes |
| [host.net.tls] | Provisional | 19.6 Net and Bytes |
| [host.net.receive] | Provisional | 19.6 Net and Bytes |
| [host.net.server] | Provisional | 19.6 Net and Bytes |
| [host.net.fake] | Open | 19.6 Net and Bytes |
| [host.bytes.type] | Provisional | 19.6 Net and Bytes |
| [host.bytes.functions] | Provisional | 19.6 Net and Bytes |
| [host.bytes.integers] | Provisional | 19.6 Net and Bytes |
| [host.random.operations] | Provisional | 19.7 Random |
| [host.random.range] | Provisional | 19.7 Random |
| [host.random.native] | Provisional | 19.7 Random |
| [host.random.fake] | Provisional | 19.7 Random |
| [json.module] | Provisional | 19.9 JSON |
| [json.tree] | Provisional | 19.9 JSON |
| [json.parse.failure] | Provisional | 19.9 JSON |
| [json.encode] | Provisional | 19.9 JSON |
| [json.read] | Provisional | 19.9 JSON |
| [json.codec] | Provisional | 19.9 JSON |
| [json.codec.shape] | Provisional | 19.9 JSON |
| [json.codec.decode] | Provisional | 19.9 JSON |
| [json.codec.unknown_fields] | Provisional | 19.9 JSON |
| [json.codec.opaque] | Provisional | 19.9 JSON |
| [json.codec.no_rename] | Provisional | 19.9 JSON |
