# Annex C. Open items

Status: Open.

This annex lists every rule whose status is Open, Draft or On hold: 101 Open and 125 Draft. None is On hold. For an Open rule it gives the question; for a Draft rule it gives the proposal. The rule text in its chapter is normative. After each chapter's table come the notes in that chapter that leave a feature for later.

The column **Blocks a first compiler** is "yes" when a first compiler can't be written without the answer, because the answer is needed for the grammar, names, types, checking of `needs` and `fails`, exhaustiveness, evaluation order, or numbers and strings, and no safe default exists. A first compiler here means one project with no packages, built to C. A Draft rule never blocks, because an implementation may follow its proposal. No rule blocks.

Annex A has no Open productions (A.11).

## C.1 Blocking items by area

None. Every rule that blocked a first compiler has an answer (review/cleanup.md, Resolved).

## C.2 All items by chapter

### Chapter 3. Lexical structure

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [lexical.source.line_end] | Open | Does only line feed end a line, or also carriage return plus line feed? | no |
| [lexical.space.indentation] | Draft | Indentation has no meaning outside multi-line strings. | no |
| [lexical.space.tab] | Open | Is a tab character allowed outside strings and comments? | no |
| [lexical.name.letters] | Open | Are letters outside ASCII allowed in names? | no |
| [lexical.name.acronym] | Open | How are acronyms written in PascalCase names, and are one-letter words allowed between others? | no |
| [lexical.name.single_letter] | Draft | A single capital letter such as `T` or `E` is a PascalCase name. | no |
| [lexical.name.wildcard] | Draft | `_` is its own token, not a name; it cannot be bound or read. | no |
| [lexical.number.no_space] | Draft | A number suffix follows the last digit with no whitespace between them. | no |
| [lexical.number.fraction_grouping] | Open | Can or must the fraction part of a number be grouped with `_`? | no |
| [lexical.number.leading_zero] | Open | Can a multi-digit integer part start with `0`, as in `007i`? | no |
| [lexical.number.bases] | Open | Do hexadecimal, octal or binary number literals exist? | no |
| [lexical.number.exponent] | Open | Can a Float literal have an exponent, as in `1.5e3f`? | no |
| [lexical.string.escape_closed] | Draft | A backslash followed by any character not in the escape list is a compile error. | no |
| [lexical.string.brace] | Draft | An unescaped `{` always starts an interpolation; a literal `{` is written `\{`. | no |
| [lexical.string.close_brace] | Open | Is a `}` that doesn't close an interpolation allowed as plain string text? | no |
| [lexical.string.unicode_escape] | Open | Is there an escape for a numeric code point, and for control characters like carriage return? | no |
| [lexical.multi_line.blank_lines] | Open | Do blank or whitespace-only lines count when finding a multi-line string's common indentation? | no |
| [lexical.multi_line.escapes] | Open | Which escapes does a backtick string allow, and how is a backtick written inside one? | no |
| [lexical.multi_line.mixed_indent] | Open | What happens when multi-line string lines mix tabs and spaces in their indentation? | no |
| [lexical.interpolation.spacing] | Open | Is whitespace allowed inside interpolation braces, as in `{ days }`? | no |
| [lexical.token.hash] | Open | Are `#{` and `#[` single tokens, or may whitespace separate `#` from the bracket? | no |
| [lexical.time.fraction] | Draft | The fraction of a second in a time literal has 1 to 9 digits. | no |
| [lexical.time.forms_only] | Draft | A time literal has only the extended forms of `time_lit`; other ISO forms go through `from`. | no |
| [lexical.time.at_digit] | Draft | `@` outside a string or a comment always starts a time literal; `@` not followed by a digit is a compile error. | no |

### Chapter 4. Modules and projects

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [modules.module.order] | Draft | File order within a module and declaration order within a file have no meaning. | no |
| [modules.module.unique] | Draft | Two top-level declarations of the same name kind in one module cannot share a name. | no |
| [modules.module.gap] | Draft | A folder that isn't a module can't hold a module. | no |
| [modules.import.member] | Draft | Type-namespace functions and variants can't be imported alone; they are always written qualified by their type. | no |
| [modules.import.repeat] | Open | Can one module appear in two imports of a file, and can one name be imported twice? | no |
| [modules.import.unused] | Open | Is an imported name that is never used a compile error? | no |
| [modules.path.plain] | Draft | A module path string has no interpolation and no escape. | no |
| [modules.path.project_reserved] | Draft | A top-level module folder named `project` is a compile error. | no |
| [modules.path.tero_reserved] | Draft | A package named `tero` is a compile error. | no |
| [modules.path.folder_case] | Draft | Each folder name in a module path is `snake_case`, as modules have `snake_case` names. | no |
| [modules.path.unknown] | Draft | A path naming no module, or an unlisted package, is a compile error. | no |
| [modules.path.package_root] | Draft | `"@stripe"` alone isn't a module path, since a package root holds no source file. | no |
| [modules.path.relative] | Open | Can a module path be relative to the importing module? | no |
| [modules.visible.chain] | Draft | Exports don't skip levels: each step down needs the parent's export. | no |
| [modules.visible.ancestor] | Draft | A module can't import its parent or another ancestor. | no |
| [modules.visible.package] | Draft | A package's top-level modules are visible; deeper ones through the package's exports. | no |
| [modules.visible.declarations] | Draft | Every top-level declaration of a visible module can be imported. | no |
| [modules.build.imports] | Draft | A project file imports only from `@tero/build`; a module file also from `project`. | no |
| [modules.build.apart] | Draft | A module file's declarations aren't declarations of its module. | no |
| [modules.project.layer_variants] | Draft | `Layer` variants have no fields, and `layers` lists each exactly once. | no |
| [modules.project.package_unique] | Draft | Two packages with the same name are a compile error. | no |
| [modules.project.version_form] | Open | What form does a version string take, and which strings count as exact? | no |
| [modules.project.source] | Open | Where is a package fetched from, and how does its name map to a source? | no |
| [modules.project.name_use] | Open | What is the project's name used for? | no |
| [modules.project.transitive] | Open | Must a package's dependencies be listed, and what happens when packages need conflicting versions of one package? | no |
| [modules.uses.covers] | Draft | A module entry in `uses` covers the modules below it visible through exports; a package entry covers the package. | no |
| [modules.uses.own] | Draft | An import needs no `uses` entry when both modules take their module file from the same folder. | no |
| [modules.layer.packages] | Draft | A package's modules belong to no layer of the project; the layer check doesn't apply to them. | no |

### Chapter 5. Names and scopes

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [names.case.state] | Draft | A machine's state names are `PascalCase`, since outside the machine they are written like variants. | no |
| [names.case.type_parameter] | Draft | A type parameter, such as `T` in `Page<T>`, is `PascalCase` because it names a type. | no |
| [names.case.project] | Open | What form does the text of the project's `name` take? | no |
| [names.case.layer] | Draft | A layer name is `PascalCase`, as a variant of `Layer`. | no |
| [names.case.package] | Draft | A package name is `snake_case`, as `package_path` requires. | no |
| [names.space.by_case] | Draft | `snake_case` and `PascalCase` names never collide, so type names and value names never clash. | no |
| [names.space.pascal_top] | Draft | In a module, with imports and prelude, a `PascalCase` top-level name refers to exactly one type, capability or machine. | no |
| [names.space.snake_top] | Draft | In a module with its imports, a `snake_case` top-level name refers to one free function or handler. | no |
| [names.space.member_unique] | Draft | Field, variant, operation and type-namespace function names are each distinct within their type or capability. | no |
| [names.scope.module_order] | Draft | A top-level declaration is in scope throughout its module, both before and after its declaration. | no |
| [names.scope.parameter] | Draft | A function's parameters are in scope throughout its whole body. | no |
| [names.scope.block] | Draft | A name bound inside a block goes out of scope when the block ends. | no |
| [names.scope.arm] | Draft | A match arm's pattern bindings are in scope only in that arm's guard and value. | no |
| [names.shadow.function_value] | Draft | A function value's parameter can't reuse a name already bound where the function value is written. | no |
| [names.unused.top_level] | Open | Is a top-level declaration that is never used a compile error? | no |
| [names.keyword.reserved] | Draft | Keywords are reserved everywhere; a program can never use a keyword as a name. | no |
| [names.keyword.after_dot] | Open | Can a keyword be used as a field or operation name after a dot? | no |
| [names.keyword.contextual_field] | Open | Inside a machine block, can a contextual keyword such as state be read as a field after a dot? | no |

### Chapter 6. Types

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [types.subtype.none] | Draft | No subtyping: a value is accepted only where exactly its own type is expected, except Never. | no |
| [types.infer.unresolved] | Draft | It's a compile error when inference can't find exactly one type; programs then add explicit type arguments. | no |
| [types.literal.int.fraction] | Draft | An Int literal with a fractional part, such as 1.5i, is a compile error. | no |
| [types.record.complete] | Draft | A record value must give every field of its type, by name or through a spread. | no |
| [types.record.field.duplicate] | Draft | Giving the same field twice in one record value is a compile error. | no |
| [types.record.spread.type] | Draft | The value after ... must have the same type as the record being built. | no |
| [types.record.spread.form] | Open | Can a record have several spreads, must a spread come first, and is a useless spread an error? | no |
| [types.sum.variant.notype] | Draft | A variant isn't a type; a variant value has the type of its sum type. | no |
| [types.sum.variant.empty] | Open | Is a variant written with empty braces, such as `\ | no |
| [types.variant.build] | Draft | Variant values with fields follow record value rules: every field given, `{ name }` shorthand applies. | no |
| [types.variant.spread] | Open | Is a `...value` spread allowed inside a variant value? | no |
| [types.brand.inner] | Open | Can a brand wrap any type or only primitives, and can it take type parameters? | no |
| [types.opaque.spread] | Draft | In another module, a record value spreading an opaque type is a compile error. | no |
| [types.opaque.pattern] | Draft | Other modules may use record patterns on an opaque type to read its fields. | no |
| [types.opaque.sum] | Open | Can `opaque` apply to sum types, and may other modules build or match their variants? | no |
| [types.generic.args.complete] | Draft | A generic type written in a type must give all its type arguments, like `Array<Invoice>`. | no |
| [types.generic.explicit] | Open | Are explicit type arguments allowed when inferable, including `Page<Invoice> { ... }` record values? | no |
| [types.collection.items] | Draft | Array and set items share one type; map keys share one type, and map values one type. | no |
| [types.array.spread.count] | Open | Can an array value hold several spreads, and is `...` allowed in map and set values? | no |
| [types.map.duplicate] | Open | Is a duplicate map key or set item a compile error, a defect, or kept once? | no |
| [types.nonzero.args] | Open | Which types may `T` be in `NonZero<T>`: `Int`, `Float`, `Decimal`, brands? | no |
| [types.equality.time] | Draft | `==` on time values compares field by field, as Temporal's `equals`; `PT1H` isn't equal to `PT60M`. | no |

### Chapter 7. Expressions

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [expressions.arithmetic.result_type] | Draft | Arithmetic results have the operands' type, since operands match and conversions are never implicit. | no |
| [expressions.arithmetic.negate_overflow] | Draft | Unary minus on the smallest Int is a defect, following the integer overflow rule. | no |
| [expressions.arithmetic.brand_limits] | Draft | Multiplication, division and unary minus don't apply to brands; only + and - do. | no |
| [expressions.arithmetic.brand_inner] | Draft | Do + and - on a brand require the wrapped type to support them? | no |
| [expressions.arithmetic.nonzero] | Open | Does arithmetic apply to NonZero<T> values, and what type does it give? | no |
| [expressions.comparison.result] | Draft | A comparison gives a Bool, since conditions match true or false. | no |
| [expressions.comparison.same_type] | Draft | Both comparison operands must have the same type; there are no implicit conversions. | no |
| [expressions.comparison.variants] | Draft | Sum-type values are equal only with the same variant and equal fields. | no |
| [expressions.comparison.collections] | Open | What does == mean on arrays, maps and sets, e.g. is map order ignored? | no |
| [expressions.comparison.function_fields] | Draft | Comparing values whose type holds a function value at any depth is a compile error. | no |
| [expressions.logic.bool] | Draft | Every logic operator operand must be Bool; there are no implicit conversions. | no |
| [expressions.field.sum] | Open | Is `value.field` allowed on a sum type when every variant has that field? | no |
| [expressions.pipe.placeholder_outside] | Draft | Writing `%` outside a pipe step is a compile error. | no |
| [expressions.interpolation.other_types] | Draft | Interpolating sum types, Option, Result, collections or functions is a compile error. | no |
| [expressions.function.inference_fails] | Open | What happens when nothing determines a function value's parameter types, like `(a, b) => a + b`? | no |

### Chapter 8. Bindings and blocks

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [bindings.block.fail.type] | Draft | A block whose last statement is `fail value;` has type Never. | no |
| [bindings.block.type] | Draft | A block ending with `return value;` has the type of `value`. | no |
| [bindings.block.empty] | Open | Is a block with no statements allowed? | no |

### Chapter 9. Matching

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [matching.match.scrutinee_literal] | Open | May a record or variant literal stand unparenthesised as the matched value despite `{` ambiguity? | no |
| [matching.arm.type] | Draft | Every arm's value must have the same type, except Never-typed arms fit any type. | no |
| [matching.arm.order] | Draft | Arms are tried top to bottom; the first matching arm with a true guard wins. | no |
| [matching.literal.float] | Open | Are Float and Decimal literals allowed as patterns? | no |
| [matching.range.types] | Open | Are range patterns allowed for Float, Decimal and String, or only Int? | no |
| [matching.range.empty] | Open | Is a range pattern `a..=b` with `a` greater than `b` a compile error? | no |
| [matching.variant.braces] | Open | Can a variant with fields be matched by qualified name without braces, as `Stage.Final`? | no |
| [matching.record.all_fields] | Draft | A record or variant pattern without `...` must list every field. | no |
| [matching.record.field_order] | Open | Must fields in a pattern follow the order of the type declaration? | no |
| [matching.brand.pattern] | Open | What is the pattern form for a brand value, such as `InvoiceId { value }`? | no |
| [matching.array.rest_position] | Open | May `...name` stand other than last, and may `...` appear without a name? | no |
| [matching.or.same_names] | Draft | Every or-pattern alternative must bind the same names with the same types. | no |
| [matching.template.alone] | Open | Is a template holding only one placeholder, `"{text}"`, allowed? | no |
| [matching.guard.bool] | Draft | A guard must have type Bool. | no |
| [matching.coverage.by_values] | Draft | Coverage holds when every possible value matches at least one unguarded arm's patterns. | no |
| [matching.coverage.int_bounds] | Draft | `..=b` covers from the smallest 64-bit Int; `a..` covers up to the largest. | no |
| [matching.coverage.arrays] | Draft | `[]` and `[name, ...rest]` together cover every array. | no |
| [matching.several.or_rows] | Open | Can `\ | no |
| [matching.let.definition] | Draft | A `let` pattern must match every value of the right side's type; otherwise compile error. | no |

### Chapter 10. Functions

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [functions.lines.order_in_line] | Open | Must names in one line follow an order, and is a repeated name a compile error? | no |
| [functions.body.return_type] | Draft | The final `return` value must have exactly the declared return type. | no |
| [functions.tail.position] | Draft | Defines which expressions are in tail position. | no |
| [functions.tail.handlers] | Open | Is a tail-position call a tail call while a same-function `with` handler, especially with cleanup, is active? | no |
| [functions.tail.function_values] | Open | Is a call to a function value in tail position a tail call? | no |

### Chapter 11. Capabilities and handlers

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [capabilities.effect.signature] | Draft | Operation declarations must annotate every parameter type and the return type, including `-> Unit`. | no |
| [capabilities.effect.generic] | Open | Can an effect declaration itself take type parameters, such as `effect Store<T>`? Operations can ([capabilities.operation.generic]). | no |
| [capabilities.tag.mixed] | Open | Can a body need both `Db` and `Db<Primary>`, and must effects declare they take tags? | no |
| [capabilities.handler.setup_statements] | Open | Can handler setup hold statements other than `let`, such as `with`? | no |
| [capabilities.handler.machine_in_setup] | Open | Can a handler's setup start a machine itself? | no |
| [capabilities.handler.complete] | Draft | A handler implements each declared operation exactly once; missing, duplicate or undeclared operations are errors. | no |
| [capabilities.handler.operation_arity] | Draft | A handler operation must name as many parameters as its declaration has. | no |
| [capabilities.handler.parameter_names] | Open | Must an operation's parameter names match the names in its effect declaration? | no |
| [capabilities.handler.operation_body] | Draft | An operation body follows function body rules: ends with `return value;`, or no return for Unit. | no |
| [capabilities.cleanup.unit] | Draft | A cleanup block gives Unit and ends without `return`. | no |
| [capabilities.cleanup.defect] | Open | Does cleanup run when a defect stops a request inside the host server's boundary? | no |
| [capabilities.with.statement_cleanup] | Draft | For a `with` statement, the handler's cleanup runs when the enclosing block ends. | no |
| [capabilities.with.setup] | Draft | Handler setup runs when the `with` is reached, before any code in its region. | no |
| [capabilities.with.handler_needs] | Draft | A handler's needed capabilities must be available where `with` is written, by handler or `needs`. | no |
| [capabilities.with.placement] | Open | Can `with` appear in match arm blocks, function value bodies, and handler setup? | no |
| [capabilities.with.unused] | Open | Is putting a handler in place whose capability goes unused in its region a compile error? | no |
| [capabilities.lambda.receiver] | Draft | A function receiving and calling a function value doesn't list that value's capabilities. | no |

### Chapter 12. Failures

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [failures.fail.unreachable] | Open | Is a statement after `fail value;` in the same block a compile error? | no |
| [failures.try.extra] | Open | Is `try` on a call that can't fail a compile error? | no |
| [failures.catch.error_type] | Draft | The Result's error type is the one caught failure type, or the union of several. | no |
| [failures.catch.unknown] | Open | Is a type in `catch<...>` that the call can't fail with a compile error? | no |
| [failures.catch.nothing] | Open | Is `catch` on a call that can't fail a compile error? | no |
| [failures.union.fail] | Open | Can a union-typed value be failed directly when the `fails` line lists every member? | no |
| [failures.generic.union] | Open | Can a use fill `E` with a union, or with Never? | no |
| [failures.generic.report] | Open | Is a breach of [failures.generic.fill] reported at the use or at the generic function? | no |
| [failures.defect.list] | Open | Which other run-time conditions, besides those already listed, are defects? | no |

### Chapter 13. Machines

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [machines.decl.rejection_type] | Draft | A machine's rejection type must be a sum type or Never; Never means it cannot reject. | no |
| [machines.decl.generic] | Open | Can a machine take type parameters? | no |
| [machines.decl.needs_exact] | Draft | A machine's needs line must list exactly the capabilities its work uses, no more, no fewer. | no |
| [machines.decl.no_fails] | Draft | A fails line above a machine is a compile error, because machines cannot fail. | no |
| [machines.initial.context_required] | Draft | A machine whose context type isn't Unit must have an initial block. | no |
| [machines.initial.unit] | Open | Can a machine whose context type is Unit have an initial block? | no |
| [machines.context.not_in_initial] | Draft | context cannot be used inside initial, since initial makes the context. | no |
| [machines.state.start_one] | Draft | A machine must have exactly one start state. | no |
| [machines.state.unique] | Draft | Two states with the same name in one machine are a compile error. | no |
| [machines.state.unreachable] | Open | Is a state that no transition can enter a compile error? | no |
| [machines.state.item_order] | Open | Must a state's work, after and on items come in a fixed order? | no |
| [machines.on.no_shadow] | Draft | Names bound by on-line or work-arm patterns must not match any field of the state. | no |
| [machines.target.fields] | Draft | A target gives every field of its state and no others; a state with no fields is named alone. | no |
| [machines.set.fields] | Draft | Each set field must be a context field, appear once, and get a value of its type. | no |
| [machines.reject.no_set] | Draft | reject takes no set; context, state, fields and running work stay unchanged. | no |
| [machines.reject.type] | Draft | The value after reject must have the machine's rejection type. | no |
| [machines.reject.events_only] | Draft | reject can appear only on an on line, never for work results or timers. | no |
| [machines.work.count] | Open | Can a state have more than one work item? | no |
| [machines.work.machines] | Open | Can work call machine operations, including those of its own machine? | no |
| [machines.after.same_moment] | Open | When two timers of one state pass at the same moment, which outcome is taken? | no |
| [machines.after.not_positive] | Open | What does a zero or negative after duration do? | no |
| [machines.capability.run_forms] | Draft | run() can be put in place with either with form from chapter 11. | no |
| [machines.capability.run_needs] | Draft | Where run() is placed, handlers must cover the machine's needs; the enclosing function lists any not provided. | no |
| [machines.capability.region_end] | Draft | When the run() region ends, its machines' unfinished work and timers are cancelled. | no |
| [machines.capability.fake_form] | Open | How is a machine-capability handler written, and which operation signatures must it implement? | no |
| [machines.capability.other_region] | Open | What do send, wait, snapshot and done do with an address from a different run() region? | no |
| [machines.wait_event.never] | Draft | With rejection type Never, wait fails only with MachineEnded, since Never has no values. | no |
| [machines.done.type] | Open | What is the type name for a snapshot whose state can only be final? | no |
| [machines.done.already_ended] | Open | What does done do when the machine already ended, finally or by region end? | no |
| [machines.address.equality] | Open | Does == work on machine addresses? | no |

### Chapter 14. Concurrency

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [tasks.capability.handler_form] | Open | How is a Tasks handler written, given its operations take function values? | no |
| [tasks.first.error_order] | Open | Are the errors in the array in item order or in the order runs end? | no |
| [tasks.first.empty] | Open | What does Tasks.first return when items is empty? | no |
| [tasks.within.limit_field] | Draft | TimedOut.After's limit field holds the duration given to Tasks.within. | no |
| [tasks.within.stop_point] | Draft | When the limit passes, the function stops at its next capability call. | no |
| [tasks.within.late_value] | Open | If the function returns after the limit but before being stopped, value or TimedOut? | no |
| [tasks.limit.type] | Open | The limit must be positive; its type is decided with validation on types. | no |
| [tasks.cancel.no_form] | Draft | User code has no form to cancel a scope; only Tasks.first, within, enclosing cancellation, machines do. | no |

- Later: built-in support for cancellable work that needs less code than a machine ([tasks.cancel.outside]).

### Chapter 15. Memory and execution

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [memory.scope.extent] | Open | Which forms make a scope for freeing: blocks, bodies, arms, function values, with regions, handlers? | no |
| [memory.scope.captured] | Open | How long does a captured value live when its function value is stored or kept in a machine? | no |
| [memory.copy.cost] | Open | Does an implementation limit its copies, so readers can tell what a line costs? | no |
| [memory.machine.free] | Open | When is a final-state machine's region freed, given holders of its address can still wait? | no |
| [memory.eval.statements] | Draft | Block statements run top to bottom, each finishing before the next starts. | no |
| [memory.defect.proven] | Open | Is an overflow provable at compile time a compile error? | no |
| [memory.defect.report] | Open | What does an implementation report when a defect stops the program, and with what exit status? | no |
| [memory.defect.explicit] | Open | Does a program have a form to stop itself with a defect for an impossible state? | no |

### Chapter 16. Host interface

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [host.clock.exact_duration] | Draft | A duration with years, months, weeks or days given to `wait`, a timer or `Tasks.within` is a defect. | no |
| [host.clock.not_positive] | Open | What does `Clock.wait` do with a zero or negative duration? | no |
| [host.wasm] | Open | Which host capabilities does a WebAssembly host provide? | no |
| [host.defect.response] | Open | What does the host server send to a client whose request a defect stopped? | no |
| [host.boundary.validation] | Open | What form checks data coming from outside the program? | no |
| [host.cancel.signal] | Open | How does a user or OS stop request, such as an interrupt, reach the program? | no |

### Chapter 17. Prelude and library

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [prelude.time_zone.offset] | Draft | `TimeZone.from` also accepts a fixed UTC offset such as `"+01:00"`. | no |
| [prelude.time_zone.id] | Draft | A TimeZone has the field `id: String`. | no |
| [prelude.duration.more] | Draft | Duration.subtract, negated and abs, and the fields sign and blank. | no |
| [prelude.date.more_fields] | Draft | Date has Temporal's other ISO fields, such as day_of_year and in_leap_year. | no |
| [prelude.date.more] | Draft | Date.to_year_month and Date.to_month_day. | no |
| [prelude.time_of_day.operations] | Draft | Time.add, subtract, until and since; add wraps past midnight. | no |
| [prelude.date_time.more] | Draft | DateTime.subtract, until, since, to_date and to_time. | no |
| [prelude.zoned.more] | Draft | ZonedDateTime.subtract, until and since, and the offset, hours_in_day and epoch_milliseconds fields. | no |
| [prelude.instant.more] | Draft | Instant.subtract, since and from_epoch_milliseconds, and the epoch_milliseconds field. | no |
| [prelude.year_month.operations] | Draft | The YearMonth operations and fields. | no |
| [prelude.month_day.operations] | Draft | The MonthDay operations and fields. | no |
| [prelude.time.later] | Draft | Further Temporal operations to add when needed: with, round, total, other largest units, constructors. | no |

- Later: a built-in `Array.sort_by<T, K>`, when programs show the need ([prelude.array.sort_by]).

### Chapter 18. Testing

- Later: model-based tests, snapshot tests, compile-fail tests and benchmarks, as tools ([host.test.kinds]).

### Chapter 19. Standard modules

| Rule | Status | Question or proposal | Blocks a first compiler |
|---|---|---|---|
| [host.net.fake] | Open | What are the parameters of `fake_net`, and how does it model the other side of a connection? | no |

- Later: a `Path` type with `join`, `parent`, `name` and `extension`, if programs show path bugs ([host.fs.paths]).
- Later: byte bodies for HTTP and `Fs.read_bytes`, when a need is shown ([host.bytes.type]).
