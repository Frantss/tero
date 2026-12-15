# Annex B. Diagnostics

Status: Draft.

This annex will catalogue the diagnostics of an implementation. Each diagnostic is keyed by the ID of the rule it reports ([notation.rule.id]). For each rule, the catalogue will give the message, the source span to mark and a suggested fix. That part isn't written yet.

The tables below list the 472 rules that a program can break, so that each one gets a diagnostic: 435 compile errors and 37 defects at run time. By status, 257 are Approved, 138 Provisional and 77 Draft. Rules with status Open or On hold aren't listed, because they bind nothing yet. Draft rules are listed, because an implementation may follow them.

The Meaning column is a summary. The rule text in its chapter is normative.

## Chapter 3. Lexical structure

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [lexical.source.encoding] | Provisional | compile error | A source file must be UTF-8 with no byte order mark |
| [lexical.source.line_end] | Provisional | compile error | A carriage return outside a string is not allowed; only a line feed ends a line |
| [lexical.space.tab] | Provisional | compile error | A tab must not appear outside strings and comments |
| [lexical.comment.no_block] | Approved | compile error | Block comments must not be used; /* does not start a comment |
| [lexical.name.forms] | Approved | compile error | Each name must be snake_case or PascalCase, matching the form its declaration kind requires |
| [lexical.name.keyword] | Approved | compile error | A keyword must not be used as a name |
| [lexical.name.digits] | Provisional | compile error | A name must not start with a digit; digits are allowed after the first character |
| [lexical.name.letters] | Provisional | compile error | A name must use ASCII letters only |
| [lexical.name.wildcard] | Draft | compile error | _ is not a name and must not be bound or read |
| [lexical.number.suffix] | Approved | compile error | A number literal must end with a type suffix i, f or d |
| [lexical.number.grouping] | Approved | compile error | An integer part with more than three digits must be grouped in threes with _ from the right; three digits or fewer must have no _ |
| [lexical.number.no_space] | Draft | compile error | A number suffix must follow the last digit directly, with no whitespace |
| [lexical.number.fraction_form] | Provisional | compile error | A Float or Decimal literal must have a fraction, as in 5.0f; 5f is an error |
| [lexical.number.fraction_grouping] | Provisional | compile error | The fraction of a number must not be grouped with _ |
| [lexical.number.leading_zero] | Provisional | compile error | An integer part with more than one digit must not start with 0 |
| [lexical.number.bases] | Provisional | compile error | A number must be written in decimal: 0x, 0o and 0b are not literals |
| [lexical.number.range] | Provisional | compile error | An Int literal must fit in 64 bits; a Decimal literal must have at most 28 significant digits |
| [lexical.string.one_line] | Approved | compile error | A double-quoted string must not contain a line break |
| [lexical.string.escape_closed] | Draft | compile error | A backslash must be followed only by one of the listed escape characters |
| [lexical.string.brace] | Draft | compile error | A literal { in a string must be written \{; an unescaped { always starts an interpolation |
| [lexical.string.unicode_escape] | Provisional | compile error | A \u{...} escape must hold one to six hexadecimal digits that name a Unicode scalar value |
| [lexical.multi_line.span] | Approved | compile error | A backtick string must span more than one line |
| [lexical.interpolation.form] | Approved | compile error | An interpolation must hold only a name or a field path, not a call, operator or other expression |
| [lexical.interpolation.printable] | Approved | compile error | An interpolated value must be of a primitive type, a brand or a time type |
| [lexical.interpolation.not_printable] | Provisional | compile error | Unit and Never values, and brands of types that aren't printable, can't be interpolated |
| [lexical.interpolation.spacing] | Provisional | compile error | An interpolation must have no whitespace inside its braces |
| [lexical.token.hash] | Provisional | compile error | #{ and #[ must be written without whitespace between # and the bracket |
| [lexical.token.angle] | Provisional | compile error | A comparison operator <, <=, > or >= must have whitespace before and after it |
| [lexical.end.semicolon] | Approved | compile error | Every statement (let, return, fail, with, call statement) must end with ; |
| [lexical.end.block_declaration] | Approved | compile error | fn, effect, handler and machine declarations must end at their closing } with no ; |
| [lexical.end.test_declaration] | Provisional | compile error | test, integration test and suite declarations must end at their closing } with no ; |
| [lexical.end.semicolon_declaration] | Approved | compile error | type and import declarations must end with ; |
| [lexical.end.signature_lines] | Approved | compile error | needs and fails lines must have no terminator |
| [lexical.comma.multi_line] | Approved | compile error | A multi-line comma-separated list must end every item, including the last, with , |
| [lexical.comma.one_line] | Approved | compile error | A one-line comma-separated list must not have a trailing comma |
| [lexical.time.checked] | Approved | compile error | A time literal must name a date or time that exists, as Temporal checks the same text |
| [lexical.time.no_zoned] | Approved | compile error | A time literal must not have a time zone in brackets; ZonedDateTime has no literal |
| [lexical.time.fraction] | Draft | compile error | The fraction of a second in a time literal must have 1 to 9 digits |
| [lexical.time.forms_only] | Draft | compile error | A time literal must use only the forms of `time_lit` |
| [lexical.time.at_digit] | Draft | compile error | `@` outside a string or a comment must be followed directly by a digit, or by a sign and a digit |

## Chapter 4. Modules and projects

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [modules.module.shared] | Approved | compile error | Files in a module see each other's declarations; a file must not import a declaration from its own module |
| [modules.module.unique] | Draft | compile error | Two top-level declarations of the same name kind in one module must not share a name |
| [modules.file.name] | Approved | compile error | A source file name must be snake_case followed by .tero. |
| [modules.file.not_in_path] | Approved | compile error | An import path must name the folder (module), never a file name. |
| [modules.module.gap] | Draft | compile error | A folder that isn't a module must not hold a module |
| [modules.module.root] | Provisional | compile error | The project root folder must hold no .tero file other than project.tero |
| [modules.import.top] | Approved | compile error | Imports must come before any other declaration in a file. |
| [modules.import.one_module] | Approved | compile error | Each import must name exactly one module, in the form `from "<path>" import { <names> }`. |
| [modules.import.by_name] | Approved | compile error | Names from other modules must be imported explicitly by name; wildcard imports are forbidden. |
| [modules.import.rename] | Approved | compile error | Renaming an import with `as` is allowed only when the name collides. |
| [modules.import.type_namespace] | Approved | compile error | Namespace functions are reached by importing their type; free functions must be imported by name before use |
| [modules.import.free] | Approved | compile error | Free functions, capabilities and machines from other modules must be imported by name. |
| [modules.import.member] | Draft | compile error | A type's namespace function or a variant must not be imported on its own. |
| [modules.import.collision_kind] | Provisional | compile error | An import that collides with a declaration of the importing module must be renamed with as |
| [modules.import.collision_which] | Provisional | compile error | When two imported names collide, at least one must be renamed with as |
| [modules.import.repeat] | Provisional | compile error | A file must import a module once, and each name once |
| [modules.import.unused] | Provisional | compile error | An imported name must be used in the file that imports it |
| [modules.path.string] | Approved | compile error | A module path must be a string literal of the form module_path |
| [modules.path.plain] | Draft | compile error | A module path string must have no interpolation and no escape |
| [modules.path.project] | Approved | compile error | A project module path must be the folder path from the project root, with folder names separated by `/`. |
| [modules.path.package] | Approved | compile error | A package module path must start with `@` and the package name, followed by the folder path inside the package. |
| [modules.path.project_file] | Approved | compile error | Only a mod.tero may import "project" |
| [modules.path.project_reserved] | Draft | compile error | A top-level module folder must not be named project |
| [modules.path.tero_reserved] | Draft | compile error | A package must not be named tero |
| [modules.path.folder_case] | Draft | compile error | Every folder name in a module path must be snake_case. |
| [modules.path.unknown] | Draft | compile error | A module path must name an existing module, and a package path must name a package listed in the project file. |
| [modules.path.package_root] | Draft | compile error | A package name alone, such as "@stripe", must not be imported from |
| [modules.path.relative] | Provisional | compile error | A module path must not be relative |
| [modules.cycle.none] | Approved | compile error | Modules must not import each other in a cycle of any length. |
| [modules.visible.internal] | Approved | compile error | A module must be visible to the importing module |
| [modules.visible.export] | Approved | compile error | A module below a visible module is visible only when its parent's mod.tero exports it |
| [modules.visible.ancestor] | Draft | compile error | A module must not import its parent or another ancestor |
| [modules.export.children] | Approved | compile error | Each exports entry must be the folder name of a child module |
| [modules.export.no_names] | Approved | compile error | A module must not export or re-export single names |
| [modules.project.file] | Approved | compile error | A project must have a project file named project.tero, written in Tero syntax. |
| [modules.build.form] | Approved | compile error | A project or module file must hold imports, optional type declarations and one function project() or module() |
| [modules.build.literal] | Approved | compile error | The build function's body must be one return of a literal of records, arrays, variants, strings and numbers, with no calls and no names other than types and variants |
| [modules.build.other] | Approved | compile error | Nothing else may appear in a project or module file |
| [modules.build.imports] | Draft | compile error | A project file must import only from @tero/build; a module file only from @tero/build and project |
| [modules.build.apart] | Draft | compile error | A source file must not see or import a module file's declarations |
| [modules.project.layer_type] | Approved | compile error | project.tero must declare the layers as a sum type named Layer |
| [modules.project.layer_variants] | Draft | compile error | Layer variants must have no fields, and layers must list each variant exactly once |
| [modules.project.packages] | Approved | compile error | Each package must give a name and a version |
| [modules.project.exact] | Approved | compile error | Each dependency must be pinned to an exact version. |
| [modules.project.package_unique] | Draft | compile error | Two packages must not have the same name |
| [modules.mod.top_level] | Provisional | compile error | A top-level module must have a mod.tero |
| [modules.uses.check] | Approved | compile error | Each uses entry must name an existing, visible module or a listed package |
| [modules.uses.import] | Approved | compile error | An import in a source file must name a module or package in the module's uses |
| [modules.layer.downward] | Approved | compile error | A uses entry must not name a module in a higher layer |

## Chapter 5. Names and scopes

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [names.case.snake] | Approved | compile error | Values, functions, fields, operations, modules and handlers must be named in snake_case. |
| [names.case.pascal] | Approved | compile error | Types, variants, capabilities and machines must be named in PascalCase. |
| [names.case.enforced] | Approved | compile error | A name in the wrong case for its kind is a compile error. |
| [names.case.state] | Draft | compile error | Machine state names must be PascalCase. |
| [names.case.type_parameter] | Draft | compile error | Type parameters must be PascalCase. |
| [names.space.pascal_top] | Draft | compile error | Within a module, together with its imports and the prelude, a PascalCase top-level name must refer to only one type, capability or machine. |
| [names.space.snake_top] | Draft | compile error | Within a module, together with its imports, a snake_case top-level name must refer to only one free function or handler. |
| [names.space.member_unique] | Draft | compile error | Field names in a record, variant names in a sum type, operation names in a capability and function names in a type namespace must each be distinct. |
| [names.scope.unknown] | Provisional | compile error | A name that resolves to nothing is an error at the name |
| [names.scope.import_file] | Provisional | compile error | A file must import the names it uses from other modules; another file's import doesn't count |
| [names.scope.let] | Provisional | compile error | A let name must not be used in its own value or before its statement |
| [names.scope.block] | Draft | compile error | A name bound inside a block can't be used after the block ends |
| [names.scope.arm] | Draft | compile error | A name bound by a match arm's pattern can only be used in that arm's guard and value |
| [names.scope.function_value] | Approved | compile error | A function value's parameters can't be used outside that function value |
| [names.scope.machine_parameter] | Approved | compile error | A machine's parameters can only be used inside its `initial` block |
| [names.scope.state_name] | Approved | compile error | State names are bare inside their machine and must be qualified by the machine's name outside it |
| [names.shadow.none] | Approved | compile error | A function can't bind a name that is already bound in the same function (no shadowing) |
| [names.shadow.function_value] | Draft | compile error | A function value's parameter can't reuse a name already bound where the function value is written (enclosing parameters or `let` names) |
| [names.shadow.top_level] | Provisional | compile error | A local name must not reuse a top-level snake_case name in scope |
| [names.unused.binding] | Approved | compile error | Every name bound by `let` or by a pattern must be used; an unused binding is a compile error |
| [names.unused.parameter] | Provisional | compile error | Every parameter, including those of machines and suites, must be used; a parameter that isn't needed must be written _ |
| [names.keyword.reserved] | Draft | compile error | A keyword can't be used as a name anywhere |
| [names.keyword.after_dot] | Provisional | compile error | A keyword must not be used as a field or operation name, in a declaration or after . |
| [names.keyword.contextual_inside] | Approved | compile error | Inside a `machine` block, a contextual keyword can't be bound as a name |
| [names.keyword.test_files] | Provisional | compile error | In a test file, test, integration, suite, check and any can't be used as names |
| [names.keyword.build_files] | Provisional | compile error | In project.tero and mod.tero, project and module can't be used as names |

## Chapter 6. Types

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [types.static.checked] | Approved | compile error | A program must be well typed; types are checked at compile time |
| [types.static.erased] | Approved | compile error | There's no form that reads a type at run time and no dynamic type such as `any` |
| [types.value.immutable] | Approved | compile error | Values can't be mutated; changing a value makes a new value |
| [types.nominal] | Approved | compile error | Two separately declared types are different even when their bodies match; one can't be used where the other is expected |
| [types.conversion.none] | Approved | compile error | There are no implicit conversions (including between number types); converting needs a visible call |
| [types.subtype.none] | Draft | compile error | There's no subtyping: a value is accepted only where its exact type is expected (except Never) |
| [types.null.none] | Approved | compile error | There's no null; a missing value must be written as `Option<T>` |
| [types.infer.body] | Approved | compile error | Function signatures must be fully annotated; types inside a body are inferred |
| [types.infer.unresolved] | Draft | compile error | Every expression's type must be inferred as exactly one type; otherwise it's a compile error and the type has to be given with a typed function |
| [types.int.range] | Approved | defect | Int is 64-bit signed; integer overflow is a run-time defect |
| [types.literal.type] | Approved | compile error | Each literal has exactly one type |
| [types.literal.int.fraction] | Draft | compile error | An Int literal must not have a fractional part, such as 1.5i |
| [types.decl.form] | Approved | compile error | A type declaration must be `type Name = body;`, where the body is a record, a sum type or a brand, and it ends with ; |
| [types.alias.none] | Approved | compile error | Type aliases are forbidden. A type body that is only another type is a compile error |
| [types.decl.recursive] | Provisional | compile error | A record type must not contain itself with no way to end; it may refer to itself only through Option, Array, Map, Set or a sum type |
| [types.record.fields] | Approved | compile error | Record fields must be written `name: Type`, with snake_case names |
| [types.record.build] | Approved | compile error | A record value must be built with the type name and braces, as in `Name { field: value, ... }` |
| [types.record.shorthand] | Approved | compile error | A field whose value is a name equal to the field name must use the shorthand `{ id }`. Writing `id: id` is a compile error |
| [types.record.complete] | Draft | compile error | A record value must give every field of its type, either by name or through a spread |
| [types.record.field.duplicate] | Draft | compile error | A record value must not give the same field twice |
| [types.record.spread.type] | Draft | compile error | The value after ... must have the type of the record being built |
| [types.record.spread.form] | Provisional | compile error | A record value must have at most one spread, written last, and the spread must copy at least one field |
| [types.tuple.none] | Approved | compile error | Tuples are forbidden. Use records instead |
| [types.sum.form] | Approved | compile error | A sum type must have at least one variant. Each variant starts with \ |
| [types.sum.variant.notype] | Draft | compile error | A variant must not be used as a type. A variant value has the type of its sum type |
| [types.sum.variant.empty] | Provisional | compile error | A variant without fields must be written by its name alone, not with empty braces |
| [types.variant.qualified] | Approved | compile error | A variant must always be qualified by its type (Type.Variant) in values and patterns, built-in types included |
| [types.variant.nofields] | Approved | compile error | A variant without fields must be written without braces |
| [types.variant.build] | Draft | compile error | A variant value must give every field by name. The shorthand applies |
| [types.variant.spread] | Provisional | compile error | A variant constructor must not contain a spread, even from the same variant |
| [types.variant.generic] | Provisional | compile error | A generic variant whose type arguments nothing fixes must write them, as in Option.None<Invoice> |
| [types.brand.build] | Approved | compile error | A brand value must be built as `Name { value: v }` and read with .value |
| [types.brand.distinct] | Approved | compile error | A brand must not be used as the type it wraps or as any other brand |
| [types.brand.inner] | Provisional | compile error | A brand must not wrap a function type, and must not take type parameters |
| [types.opaque.form] | Approved | compile error | `opaque` may only come before a record type or brand declaration |
| [types.opaque.build] | Approved | compile error | Only the declaring module may build values of an opaque type. Other modules may only name the type and read its fields or .value |
| [types.opaque.spread] | Draft | compile error | Outside the declaring module, a record value must not spread an opaque type |
| [types.generic.params] | Approved | compile error | Type parameters must be written in angle brackets on types and functions |
| [types.generic.noclass] | Approved | compile error | Programs must not declare or use type classes, traits or constraints, and generic code must not call behaviour defined per type |
| [types.generic.args.complete] | Draft | compile error | A generic type written in a type annotation must supply all its type arguments (Array<Invoice>, not Array) |
| [types.generic.infer] | Approved | compile error | When nothing in the body supplies a call's type arguments, the call must name them explicitly (e.g. Array.empty<Invoice>()) |
| [types.generic.explicit] | Provisional | compile error | A call, record value or variant value must not write type arguments that inference finds from where it is written |
| [types.generic.equality] | Provisional | compile error | A type parameter used with == must not be filled with a type that holds a function value |
| [types.option.wrap] | Approved | compile error | A T value must not be used where Option<T> is expected; the program must build Option.Some { value } explicitly |
| [types.union.form] | Approved | compile error | A union must be written A \ |
| [types.array.literal] | Approved | compile error | Array, map and set values must be written as [..], #{ k: v } and #[..] literals, following the trailing-comma rule |
| [types.collection.items] | Draft | compile error | All items of an array or set literal must share one type, and all keys and all values of a map literal must each share one type |
| [types.array.spread.count] | Provisional | compile error | A map or set value must not have a spread |
| [types.collection.empty] | Approved | compile error | An empty [] is allowed only where its type is known; otherwise an empty collection must be made with a typed function like Map.empty<K, V>() |
| [types.collection.empty.literal] | Provisional | compile error | [], #{} and #[] are allowed only where the context fixes the type |
| [types.map.key] | Provisional | compile error | A map key or set item must be of a type that == applies to |
| [types.map.duplicate] | Provisional | compile error | A literal map key or set item must not be written twice in one value |
| [types.nonzero.form] | Approved | compile error | A NonZero value must be made with NonZero.from(n), which gives an Option (None when n is zero), so the result must be handled as an Option |
| [types.nonzero.args] | Provisional | compile error | NonZero<T> must have Int or Decimal for T |
| [types.nonzero.literal] | Provisional | compile error | A zero literal, `-0i` included, must not stand where NonZero<T> is expected; a `-` directly before a non-zero literal is part of the literal |
| [types.ordering.sort] | Approved | compile error | Sorting values of types other than Int, Float, Decimal or String requires passing a compare function |
| [types.equality.hook.none] | Approved | compile error | A program must not define its own equality or ordering; there is no operator overloading or lookup by name |

## Chapter 7. Expressions

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [expressions.form.no_index] | Approved | compile error | There is no index expression; array elements must be read with Array.get(items, index), which returns an Option |
| [expressions.precedence.chained_comparison] | Approved | compile error | Comparison operators can't be chained |
| [expressions.precedence.and_or] | Approved | compile error | and and or have no relative precedence, so they must not be mixed without parentheses |
| [expressions.arithmetic.operators] | Approved | compile error | Arithmetic operators +, -, *, / and unary - may be applied only to Int, Float and Decimal |
| [expressions.arithmetic.same_type] | Approved | compile error | Both operands of +, - and * must have the same number type; there is no implicit conversion |
| [expressions.arithmetic.divisor] | Approved | compile error | For /, the left operand must be a number type T and the divisor must be NonZero<T>; division by zero is a compile error |
| [expressions.arithmetic.no_remainder] | Approved | compile error | There is no remainder operator; the remainder must be computed with Int.remainder(a, b), and % only means the pipe placeholder |
| [expressions.arithmetic.negate_overflow] | Draft | defect | Unary `-` must not be applied to the smallest Int. Doing so is a run-time defect. |
| [expressions.arithmetic.brand] | Approved | compile error | `+` and `-` on brands must take two operands of the same brand. |
| [expressions.arithmetic.brand_limits] | Draft | compile error | `*`, `/` and unary `-` must not be applied to brand values. |
| [expressions.arithmetic.brand_inner] | Draft | compile error | + and - on a brand need the wrapped type to support them |
| [expressions.arithmetic.nonzero] | Provisional | compile error | Arithmetic must not be applied to a NonZero value: read it with NonZero.value |
| [expressions.arithmetic.strings] | Approved | compile error | `+` can't join Strings |
| [expressions.comparison.same_type] | Draft | compile error | Both operands of a comparison must have the same type. |
| [expressions.comparison.functions] | Approved | compile error | Function values must not be compared. |
| [expressions.comparison.function_fields] | Draft | compile error | Values whose type holds a function value at any depth must not be compared. |
| [expressions.comparison.ordering] | Approved | compile error | `<`, `<=`, `>`, `>=` may only be applied to numbers, Strings, the time types other than MonthDay and TimeZone, and brands of these. Other values are ordered by calling a function. |
| [expressions.comparison.duration_order] | Approved | defect | Durations with years, months or weeks must not be ordered, unless equal unit by unit |
| [expressions.logic.bool] | Draft | compile error | Every operand of a logic operator must have type Bool. |
| [expressions.logic.no_mixing] | Approved | compile error | `and` and `or` must not be mixed in one expression without parentheses grouping one of them. |
| [expressions.call.positional] | Approved | compile error | Calls must pass exactly one positional argument per parameter, in order. Named arguments are not allowed. |
| [expressions.call.qualified] | Approved | compile error | A call to a function belonging to a type, capability or machine must be qualified by that type, capability or machine name. |
| [expressions.call.bare] | Approved | compile error | A call to a free function must use its bare name. |
| [expressions.call.no_dot_call] | Approved | compile error | Methods must not be called with a dot on a value. `.` after a value is only field access. |
| [expressions.field.record] | Approved | compile error | `value.field` must name a field that exists on the record type. |
| [expressions.field.sum] | Provisional | compile error | A field must not be read from a sum type with .: read it with match |
| [expressions.pipe.steps] | Approved | compile error | Each pipe step after `\ |
| [expressions.pipe.two_steps] | Approved | compile error | A pipe must have at least two steps. |
| [expressions.pipe.placeholder] | Approved | compile error | Each pipe step must contain the `%` placeholder exactly once. |
| [expressions.pipe.placeholder_outside] | Draft | compile error | `%` must not be written outside a pipe step. |
| [expressions.pipe.placeholder_depth] | Provisional | compile error | % must stand only as a whole argument of the step's call |
| [expressions.interpolation.other_types] | Draft | compile error | An interpolation must not print sum types, Option, Result, collections or functions. |
| [expressions.function.form] | Approved | compile error | A function value must put its parameters in parentheses, then `=>`, then an expression or a block. A block body must end with `return`. |
| [expressions.function.inferred] | Approved | compile error | A function value must not carry type annotations. Its parameter and result types are inferred. |
| [expressions.function.effects] | Approved | compile error | The function that encloses a function value must list the function value's capabilities in its own `needs` line. |

## Chapter 8. Bindings and blocks

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [bindings.let.immutable] | Approved | compile error | Bindings can't change: no `var`, no `mut`, no assignment |
| [bindings.let.notype] | Approved | compile error | A `let` must not have a type annotation; use a typed function such as `Array.empty<T>()` where the value gives no type |
| [bindings.let.pattern] | Approved | compile error | A `let` pattern must be one that can't fail; a refutable pattern is a compile error |
| [bindings.block.value] | Approved | compile error | A block must give its value with `return value;` as its last statement |
| [bindings.block.return.last] | Approved | compile error | `return` may appear only as the last statement of a block; no early return |
| [bindings.block.uses] | Approved | compile error | A block may be used as a value only as a `let` value, a match arm's value, a function value body, or a function body |
| [bindings.block.only] | Provisional | compile error | A block can't appear outside a let value, an arm value, a function or function value body, and catch and with bodies |
| [bindings.block.terminator] | Approved | compile error | Every statement must end with `;`, including a `let` whose value is a block (`;` after `}`) |
| [bindings.block.unit] | Provisional | compile error | A block of type Unit must end without return; return (); is an error |
| [bindings.block.drop] | Approved | compile error | Only a Unit call can stand alone; drop other values with `let _` |
| [bindings.block.empty] | Provisional | compile error | A block must have at least one statement |
| [bindings.constant.value] | Approved | compile error | A constant's value must not call a user function or a capability operation |
| [bindings.constant.compile_time] | Approved | compile error | A constant's value must not fail when worked out while compiling, and constants must not refer to each other in a cycle |

## Chapter 9. Matching

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [matching.match.only_branching] | Approved | compile error | `match` is the only branching form; no `if` and no conditional operator |
| [matching.match.scrutinee_literal] | Provisional | compile error | A record or variant value as the matched value must be in parentheses |
| [matching.arm.value] | Approved | compile error | An arm's value must be an expression or a block ending with `return` or `fail` |
| [matching.arm.type] | Draft | compile error | All arm values must have the same type, except arms of type Never |
| [matching.arm.unreachable] | Approved | compile error | An arm can't be unable to match |
| [matching.pattern.kinds] | Approved | compile error | Patterns must be one of: literals, inclusive ranges, qualified variants, records, arrays, or-patterns, `as`, string templates, names, `_` |
| [matching.literal.float] | Provisional | compile error | A Float literal must not be used as a pattern |
| [matching.range.forms] | Approved | compile error | Range patterns must be inclusive (`a..=b`, `..=b`, `a..`); there is no exclusive range |
| [matching.range.types] | Provisional | compile error | A range pattern must be for Int or Decimal values; a Float or String bound is an error |
| [matching.range.empty] | Provisional | compile error | A range pattern must not have its lower bound above its upper bound |
| [matching.variant.no_fields] | Approved | compile error | A variant without fields must be matched by its qualified name alone, e.g. `Stage.NotDue` |
| [matching.variant.braces] | Provisional | compile error | A variant with fields must be matched with braces |
| [matching.record.all_fields] | Draft | compile error | A record or variant pattern without `...` must list every field |
| [matching.array.rest_position] | Provisional | compile error | An array pattern must not have more than one `...` |
| [matching.or.same_names] | Draft | compile error | Every alternative of an or-pattern must bind the same names with the same types |
| [matching.template.separated] | Approved | compile error | Any two template placeholders must be separated by literal text |
| [matching.type.pattern] | Provisional | compile error | A type pattern may stand only at a position whose type is a union of failure types |
| [matching.template.alone] | Provisional | compile error | A string template pattern must have literal text besides its placeholders |
| [matching.guard.bool] | Draft | compile error | A guard condition must have type Bool |
| [matching.guard.no_coverage] | Approved | compile error | Guarded arms never count toward coverage |
| [matching.guard.effects] | Provisional | compile error | A guard must use no capabilities and contain no call that can fail |
| [matching.coverage.complete] | Approved | compile error | A match must cover every case with unguarded arms; an unmatched value is a compile error |
| [matching.coverage.no_wildcard_variants] | Approved | compile error | `_` must not be used at any position whose type is a sum type, at any depth |
| [matching.coverage.listed_variants] | Approved | compile error | Remaining variants of a sum type must be listed by name after arms for some variants |
| [matching.coverage.sole_name] | Approved | compile error | A name may stand for a whole sum-type value only when it is the only arm for that position |
| [matching.coverage.position] | Provisional | compile error | A name or _ may cover a sum-type value at a position only when no other arm tests a variant at that position |
| [matching.coverage.ignored_fields] | Approved | compile error | `...` can't skip the `error` field of `Result.Err` |
| [matching.coverage.unions] | Approved | compile error | A match on a Result with a union error type must cover every variant of every sum type in the union |
| [matching.several.count] | Approved | compile error | Each arm must have exactly as many patterns as there are matched values |
| [matching.let.definition] | Draft | compile error | A `let` pattern that can fail (doesn't match every value of the type) is a compile error |

## Chapter 10. Functions

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [functions.declaration.form] | Approved | compile error | A function declaration must be `fn name(params) -> ReturnType { ... }` |
| [functions.declaration.annotated] | Approved | compile error | Every parameter type and the return type (including `-> Unit`) must be written |
| [functions.declaration.no_overloading] | Approved | compile error | Two functions with the same name in one module's free functions or one type namespace are a compile error |
| [functions.declaration.nested] | Provisional | compile error | A fn declaration must appear only at the top level |
| [functions.lines.position] | Approved | compile error | `needs` and `fails` lines must go on their own lines above `fn`, `needs` before `fails` |
| [functions.lines.only_when_needed] | Approved | compile error | A program must not write an empty `needs` or `fails` line |
| [functions.lines.order_in_line] | Provisional | compile error | The names of a needs or fails line must be in alphabetical order, each once |
| [functions.namespace.owner_module] | Provisional | compile error | Only the module that declares a type may declare functions in its namespace |
| [functions.namespace.other_kinds] | Provisional | compile error | A fn must not be declared in the namespace of a capability or a machine |
| [functions.parameter.form] | Approved | compile error | Each parameter must be written `name: Type` |
| [functions.parameter.required] | Approved | compile error | Parameters must not have default values or be optional; every parameter is required |
| [functions.parameter.no_patterns] | Approved | compile error | A parameter must be a plain name, not a pattern; destructure with `let` in the body |
| [functions.body.block] | Approved | compile error | A function body must be a block ending with `return value;` |
| [functions.body.unit] | Approved | compile error | A function returning Unit must end without `return` |
| [functions.body.return_type] | Draft | compile error | The final `return` value must have the declared return type |
| [functions.recursion.stack] | Approved | defect | Non-tail calls use stack space; running out of stack is a run-time defect |

## Chapter 11. Capabilities and handlers

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [capabilities.effect.form] | Approved | compile error | An effect must be declared as `effect Name { operations }` with no trailing `;` |
| [capabilities.effect.operation] | Approved | compile error | Each operation declaration must end with `;` and must not have a body |
| [capabilities.effect.signature] | Draft | compile error | An operation declaration must annotate every parameter type and the return type, including `-> Unit` |
| [capabilities.effect.fails] | Approved | compile error | An operation that can fail must have a `fails` line directly above it; without one it must not fail |
| [capabilities.effect.only_failures] | Approved | compile error | A `needs` line must not appear above an effect declaration or an operation |
| [capabilities.effect.generic] | Provisional | compile error | An effect declaration must not take type parameters |
| [capabilities.needs.complete] | Approved | compile error | A `needs` line must list every capability the body uses |
| [capabilities.needs.used] | Approved | compile error | A `needs` line must not list a capability the body doesn't use |
| [capabilities.call.qualified] | Approved | compile error | An operation must be called with its capability as namespace, positional arguments, and the tag for tagged capabilities |
| [capabilities.call.waits] | Approved | compile error | Operation calls block until return; there is no `async` or `await` |
| [capabilities.tag.form] | Approved | compile error | A tagged capability must be written `Name<Tag>` in `needs` lines and calls |
| [capabilities.tag.listed] | Approved | compile error | Each tagged capability (e.g. Db<Primary>, Db<Replica>) must be listed separately in a `needs` line |
| [capabilities.tag.mixed] | Provisional | compile error | A capability must be used either with a tag or without one, never both |
| [capabilities.handler.form] | Approved | compile error | A handler must be declared as `handler Name(params) -> Capability { ... }`, ending at `}` with no `;` |
| [capabilities.handler.body_order] | Approved | compile error | A handler body must be ordered setup `let`s, then operations, then an optional `cleanup`; any other order is a compile error |
| [capabilities.handler.setup_statements] | Provisional | compile error | The setup of a handler must hold only let statements |
| [capabilities.handler.needs] | Approved | compile error | A handler's `needs` line must list every capability its setup, operations and cleanup use |
| [capabilities.handler.not_self] | Approved | compile error | A handler must not need the capability it implements |
| [capabilities.handler.fails] | Approved | compile error | A handler's `fails` line covers setup only; putting a handler with failing setup in place must be marked as able to fail |
| [capabilities.handler.stateless] | Approved | compile error | A handler must hold no mutable state; it may hold a machine address and must then name the machine in `needs` |
| [capabilities.handler.machine_start] | Approved | compile error | Code putting a handler in place must start any machine the handler uses and pass it the machine's address |
| [capabilities.handler.machine_in_setup] | Provisional | compile error | Handler setup must not start a machine |
| [capabilities.handler.complete] | Draft | compile error | A handler must implement each operation of its capability exactly once; missing, duplicate or undeclared operations are compile errors |
| [capabilities.handler.operation_types] | Approved | compile error | Operations must be written without types; writing a parameter or result type is a compile error |
| [capabilities.handler.operation_arity] | Draft | compile error | An operation must name as many parameters as its declaration has |
| [capabilities.handler.parameter_names] | Provisional | compile error | A handler operation must name its parameters as the effect declaration does |
| [capabilities.handler.operation_body] | Draft | compile error | An operation body must follow function-body rules: end with `return value;`, or no `return` when returning Unit |
| [capabilities.handler.operation_fails] | Approved | compile error | An operation body may fail only with failures in its declaration's `fails` line |
| [capabilities.handler.returns_once] | Approved | compile error | Operation calls return exactly once; there is no form to resume twice, not resume, or capture the continuation |
| [capabilities.cleanup.no_fail] | Approved | compile error | A cleanup block must not fail; `try` or `fail` in it is a compile error, failing calls must be handled with `catch` |
| [capabilities.cleanup.unit] | Draft | compile error | A cleanup block must give Unit and end without `return` |
| [capabilities.cleanup.only_handlers] | Approved | compile error | A `cleanup` block may appear only in handlers |
| [capabilities.with.region] | Approved | compile error | A function value must not leave the region of a handler it uses, directly or through a capture |
| [capabilities.with.handler_needs] | Draft | compile error | Each capability a handler needs must be available at the `with` site, via an in-place handler or the enclosing `needs` line |
| [capabilities.with.fails] | Approved | compile error | Putting a handler with failing setup in place must be marked as able to fail; failures go to the enclosing body |
| [capabilities.with.fails_form] | Provisional | compile error | A handler whose setup can fail is put in place with with try; try with and catch on with are errors |
| [capabilities.with.block_value] | Provisional | compile error | A with block used as a statement must end with ; |
| [capabilities.with.placement] | Provisional | compile error | A with must not stand in handler setup |
| [capabilities.with.unused] | Provisional | compile error | A handler must not be put in place when nothing in its region uses its capability, unless the capability has no operation and the handler has a `cleanup` block |
| [capabilities.lambda.escape] | Approved | compile error | A stored or returned function value must not use capabilities. Storage includes a record, variant, collection or returned function value that a generic call builds from an argument or a callback result |
| [capabilities.lambda.escape_check] | Approved | compile error | A parameter of function type must not be stored, even through a generic call, or returned; only a function value written in place can be |
| [capabilities.group.not_empty] | Provisional | compile error | A handler group must hold at least one with line |

## Chapter 12. Failures

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [failures.outcome.absence] | Approved | compile error | Absence must be expressed as Option; there is no null |
| [failures.type.sum] | Approved | compile error | A failure must be a value of a sum type; there is no separate failure declaration form |
| [failures.type.only_sum] | Approved | compile error | `fails` lines and `fail` values must use only sum types; records, brands, primitives, collections and function types are compile errors |
| [failures.fails.complete] | Approved | compile error | `fails` line must list every failure type the function can end with |
| [failures.fails.used] | Provisional | compile error | `fails` line must not list a failure type the function can't end with |
| [failures.fails.no_union] | Approved | compile error | `fails` line must separate types with `,`; a union `A \ |
| [failures.fail.form] | Approved | compile error | `fail value` must be written as a statement `fail value;` or as a match arm's value |
| [failures.fail.unreachable] | Provisional | compile error | fail must be the last statement of its block |
| [failures.try.marked] | Approved | compile error | Every call that can fail must be marked with `try` or `catch` where it is made |
| [failures.try.passes_on] | Approved | compile error | A failure propagated by `try` must have a type listed in the current function's `fails` line |
| [failures.try.one_call] | Approved | compile error | `try` marks only the one call it precedes; a failing call in an argument needs its own mark |
| [failures.keyword.scope] | Approved | compile error | `try` can't stand before a block |
| [failures.try.one_per_statement] | Approved | compile error | A statement can contain at most one call that can fail |
| [failures.try.pipe] | Approved | compile error | In a pipe, `try`/`catch` must be placed on the step they apply to: `\ |
| [failures.try.extra] | Provisional | compile error | `try` must mark a call that can fail |
| [failures.handle.only_catch] | Approved | compile error | Code must not write handlers for failures; `catch` is the only failure handler |
| [failures.catch.some] | Approved | compile error | `catch<A>` handles only `A`; several types must be written `catch<A \ |
| [failures.catch.rest] | Approved | compile error | When `catch<...>` leaves failure types unhandled, the call must also be marked `try`, written `try catch<A> call(...)` with `try` first |
| [failures.catch.unknown] | Provisional | compile error | catch must not name a type that the call can't fail with |
| [failures.catch.nothing] | Provisional | compile error | `catch` requires a call or block that can fail, except in machine work |
| [failures.union.where] | Approved | compile error | A union of sum types may appear only as a Result's error type or in `catch<...>`'s type list |
| [failures.union.members] | Approved | compile error | Each member of a union must be a sum type |
| [failures.union.identity] | Provisional | compile error | A union must not name one type more than once |
| [failures.generic.fill] | Approved | compile error | Each use of a generic function must fill a failure type parameter `E` with a sum type |
| [failures.generic.union] | Provisional | compile error | A failure type parameter must not be filled with a union or Never |
| [failures.lambda.no_fail] | Approved | compile error | A function value must not contain `try` or `fail`; it must handle every call that can fail with `catch` |
| [failures.elsewhere.none] | Approved | compile error | Machine transitions and function values, including stored ones and `Tasks` work, must not be able to fail; they must use `catch` |
| [failures.elsewhere.machine] | Approved | compile error | Machine work must not fail; it must always use `catch` |
| [failures.elsewhere.cleanup] | Approved | compile error | A handler's cleanup block must not be able to fail |

## Chapter 13. Machines

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [machines.decl.form] | Approved | compile error | A machine must be declared as `machine` PascalCase name, a parameter list, and type Machine<Context, Event, Rejection>, with a body holding an optional initial block and the states |
| [machines.decl.context_type] | Approved | compile error | A machine's context type must be a record type, or Unit when the machine has no context |
| [machines.decl.rejection_type] | Draft | compile error | A machine's rejection type must be a sum type or Never; a machine with Never can't reject |
| [machines.decl.event_type] | Provisional | compile error | A machine's event type must be a sum type |
| [machines.decl.generic] | Provisional | compile error | A machine declaration must not take type parameters |
| [machines.decl.needs] | Approved | compile error | A machine's needs line must list the capabilities its work uses |
| [machines.decl.needs_exact] | Draft | compile error | Work using a capability missing from the needs line is a compile error, and so is a listed capability that no work uses |
| [machines.decl.no_fails] | Draft | compile error | A machine must not have a fails line |
| [machines.initial.returns] | Approved | compile error | initial must read the machine's parameters and return the context |
| [machines.initial.pure] | Approved | compile error | initial must be pure: no capabilities and no failure |
| [machines.initial.required] | Approved | compile error | A machine with parameters must have initial |
| [machines.initial.unit] | Provisional | compile error | A machine whose context type is Unit has no initial block and no parameters |
| [machines.initial.context_required] | Draft | compile error | A machine whose context type isn't Unit must have initial |
| [machines.context.not_in_initial] | Draft | compile error | context must not be used inside initial |
| [machines.state.block] | Approved | compile error | Each non-final state must be one block that says what it does with every event |
| [machines.state.start] | Approved | compile error | The start state is marked `start state Name { ... }` and must have no fields |
| [machines.state.start_one] | Draft | compile error | A machine must have exactly one start state |
| [machines.state.fields] | Approved | compile error | State fields are set by the entering transition and must not change while in that state; changing data goes in the context |
| [machines.state.final] | Approved | compile error | A final state is `final state Name;` and must have no fields, no block, and take no events |
| [machines.state.unreachable] | Provisional | compile error | A state that can't be reached from the start state through on, after and work targets is an error at that state |
| [machines.state.item_order] | Provisional | compile error | The items of a state come in the order work, after, on; an item out of place is an error |
| [machines.state.unique] | Draft | compile error | State names within a machine must be unique |
| [machines.on.form] | Approved | compile error | Event handlers must be written `on Pattern => Outcome;`, with `\ |
| [machines.on.cover] | Approved | compile error | Every non-final state must handle every event with an on line that has no `when`; lines with `when` don't count toward coverage |
| [machines.on.explicit] | Approved | compile error | Ignoring an event takes an explicit `stay` line; no event is ignored implicitly |
| [machines.on.no_shadow] | Draft | compile error | Names bound in an on pattern or work arm must not match a field of the state |
| [machines.on.unreachable] | Provisional | compile error | An on line whose events earlier lines without when already cover is an error |
| [machines.target.fields] | Draft | compile error | A target must give every field of its state and no other field; a state with no fields is named alone |
| [machines.target.type] | Provisional | compile error | A transition may appear only on the right side of on, after and work arms, or as an arm value of a match there |
| [machines.set.fields] | Draft | compile error | Each `set` field must be a context field, appear once, and get a value of that field's type |
| [machines.reject.no_set] | Draft | compile error | `reject` must not take a `set` |
| [machines.reject.type] | Draft | compile error | The value after `reject` must have the machine's rejection type |
| [machines.reject.events_only] | Draft | compile error | `reject` may appear only on an `on` line, not in work arms or `after` lines |
| [machines.transition.pure] | Approved | compile error | Transitions (initial, on, when, set values, work arms, after durations) must use no capabilities; only the call after `work catch` may |
| [machines.transition.no_fail] | Approved | compile error | `try` and `fail` inside a machine are a compile error |
| [machines.work.capability] | Approved | compile error | The work call must be a call to a capability operation; its arguments may read only state fields and context |
| [machines.work.count] | Provisional | compile error | A state has at most one work item |
| [machines.work.machines] | Provisional | compile error | A machine must not list its own machine in its needs line, and its work must not call an operation of its own machine |
| [machines.work.catch] | Approved | compile error | Work must use `catch`; work without `catch` is a compile error |
| [machines.work.arms] | Approved | compile error | Work arms must cover every case of the call's Result, like an exhaustive `match` |
| [machines.work.catch_kinds] | Provisional | compile error | Work must use plain catch; catch<...> in work is an error |
| [machines.work.cant_fail] | Provisional | compile error | Work on a call that can't fail must write only a Result.Ok arm |
| [machines.after.duration] | Approved | compile error | The `after` duration must have type Duration; it may read state fields and context and is computed once on entry |
| [machines.after.clock] | Approved | compile error | A machine with an `after` line must list Clock in its needs line |
| [machines.after.fixed_time] | Approved | compile error | No fixed-time form for timers in a machine; only durations are allowed |
| [machines.capability.needs] | Approved | compile error | A function calling a machine's operations must list the machine in its `needs` line |
| [machines.capability.run_needs] | Draft | compile error | Where `with M.run()` is written, every capability in the machine's `needs` must have a handler or be listed by the enclosing function |
| [machines.start] | Approved | compile error | `M.start(args)` must be given the machine's parameters in order; it returns `Address<M>` and can't fail |
| [machines.wait_event.rejection] | Approved | compile error | A function calling `wait` must list the rejection type in its `fails` line unless it handles it |
| [machines.ops.ended] | Approved | compile error | Calls to send, wait and snapshot can fail with MachineEnded, so they must be handled as failing calls (try/catch). |
| [machines.done] | Approved | compile error | A match on the state from done covers only the final states; it must not include arms for non-final states. |
| [machines.done.type] | Provisional | compile error | A FinalSnapshot<M> and a Snapshot<M> are different types and don't convert |
| [machines.done.final_required] | Approved | compile error | done must not be called on a machine that has no final state; doing so is a compile error. |
| [machines.done.no_fail] | Approved | compile error | done can't fail, so a call to it must not be treated as a failing call (no try). |
| [machines.capability.other_region] | Provisional | defect | `done` on a machine whose region has ended stops the program, even if the machine had reached a final state, because its region is freed |
| [machines.address.equality] | Provisional | compile error | `==` and `!=` must not compare an address or a value whose type holds an address, and an address must not be a map key or a set item |
| [machines.background] | Approved | compile error | Work that outlives its call must be handed to a machine by sending an event, and the function must list the machine in needs. No other form lets work outlive its call. |

## Chapter 14. Concurrency

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [tasks.capability.needs] | Approved | compile error | A function that calls a Tasks operation must list Tasks in its needs line. |
| [tasks.capability.operations] | Approved | compile error | Only Tasks.all, Tasks.first and Tasks.within run work concurrently; no other concurrency form exists. |
| [tasks.first.result] | Approved | compile error | The function given to Tasks.first must return a Result. |
| [tasks.within.caller] | Approved | compile error | A call to Tasks.within must be marked with try or catch. Unless the caller handles it, its fails line must list TimedOut. |
| [tasks.within.clock] | Approved | compile error | A function that calls Tasks.within must list Clock in its needs line |
| [tasks.limit.required] | Approved | compile error | Tasks.all and Tasks.first must be given a concurrency limit; leaving it out is a compile error. |
| [tasks.limit.below_one] | Provisional | defect | A Tasks.all or Tasks.first limit below 1i is a defect |
| [tasks.scope.no_handles] | Approved | compile error | There are no task handles: no form may start work and return before that work ends. |
| [tasks.fail.call_unmarked] | Approved | compile error | Calls to Tasks.all and Tasks.first must not be marked with try. |
| [tasks.capture] | Approved | compile error | Values come into a task only by capture; there are no channels. |
| [tasks.share.machines] | Approved | compile error | Tasks share state only by sending events to machines; shared memory doesn't exist. |
| [tasks.cancel.no_form] | Draft | compile error | User code has no form that cancels a scope; scopes are cancelled only by Tasks.first, Tasks.within, an enclosing scope's cancellation, or a machine leaving a state. |

## Chapter 15. Memory and execution

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [memory.value.semantics] | Approved | compile error | No references can be used; values have value semantics, and the program can't observe whether a value is shared or copied |
| [memory.value.mutable] | Approved | compile error | Only machine state may be mutable; data declared in functions must not be mutated |
| [memory.alloc.none] | Approved | compile error | A program must not allocate or free memory explicitly |
| [memory.scope.lifetime] | Approved | compile error | A program must not write lifetime annotations; the implementation must accept every otherwise valid program, whatever way values flow between scopes |
| [memory.defect.definition] | Approved | defect | Integer overflow, running out of memory and running out of stack are run-time defects |
| [memory.defect.overflow] | Approved | defect | Int operations (+, -, *, /, unary -) must not produce a result outside the 64-bit signed range, or it is a run-time defect |
| [memory.defect.memory] | Approved | defect | Running out of memory is a run-time defect |
| [memory.defect.explicit] | Provisional | defect | Evaluating `Never.unreachable(reason)` stops the program with the supplied reason and the call's source position |

## Chapter 16. Host interface

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [host.reach.capability] | Approved | compile error | Files, network, database, clock, random, environment, arguments and console must be reached only through capabilities |
| [host.reach.foreign] | Approved | compile error | C or JavaScript libraries must be reached only through host-provided capabilities, never called directly |
| [host.clock.exact_duration] | Draft | defect | A duration given to Clock.wait, a machine timer or Tasks.within must have no years, months, weeks or days |
| [host.run.stalled] | Provisional | defect | A program with no ready task, no host operation and no timer that hasn't returned from main stops with a defect |
| [host.entry.main] | Approved | compile error | The entry point must be `fn main() -> ExitCode` with no parameters |
| [host.entry.real_handlers] | Approved | compile error | Host handlers may be put in place only in `main`; doing so in any other function is a compile error |
| [host.entry.exit_code] | Provisional | defect | ExitCode.Failure must have a code from 1 to 255 |
| [host.entry.signature] | Approved | compile error | main must have no needs line; it may have a fails line |
| [host.entry.count] | Provisional | compile error | A program must have exactly one main |
| [host.entry.server_main] | Provisional | compile error | Http.serve may be called only in the body of main |

## Chapter 17. Prelude and library

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [prelude.no_import] | Approved | compile error | Names not in the prelude that come from outside the module must be imported. |
| [prelude.name_clash] | Provisional | compile error | A program must not declare a top-level name that the prelude uses |
| [prelude.library.out_of_range] | Provisional | defect | A library function must not get an argument that is wrong for every value, such as a radix of 1i |
| [prelude.number.convert] | Provisional | compile error | Number conversions are in the source type's namespace; there is no Decimal.from_int or similar |
| [prelude.number.clamp] | Provisional | defect | clamp must not be given a low greater than high |
| [prelude.int.radix] | Provisional | defect | Int.to_string_radix and Int.parse_radix must get a radix from 2 to 36 |
| [prelude.int.division] | Provisional | defect | Int.floor_divide must not give a result outside the range of Int |
| [prelude.int.defects] | Provisional | defect | Int.abs of the smallest Int, a negative or overflowing Int.power, the first overflow in a left-to-right Int.sum or Int.product, and a shift count outside 0 to 63 are defects |
| [prelude.int.gcd] | Provisional | defect | Int.gcd must not give 2^63 |
| [prelude.float.to_fixed] | Provisional | defect | Float.to_fixed must not get a negative number of decimals |
| [prelude.decimal.round] | Provisional | defect | Decimal.round and Decimal.round_half_up must get places from 0 to 28 |
| [prelude.decimal.power] | Provisional | defect | Decimal.power must not get a negative exponent or give a result too large to fit |
| [prelude.decimal.empty] | Provisional | defect | Decimal.sum must not give a result too large to fit |
| [prelude.string.pad] | Provisional | defect | String.pad_start and String.pad_end must not get an empty fill |
| [prelude.array.get_signature] | Provisional | compile error | Array.get must be called with an Array<T> and an Int index, and its result is Option<T> (None when the index is out of range) |
| [prelude.array.empty] | Provisional | compile error | Array.empty<T>() takes no arguments and gives an empty Array<T> |
| [prelude.array.equality] | Provisional | compile error | Array functions that compare items or keys with == must not be used with a type that holds a function value |
| [prelude.array.groups] | Provisional | defect | Array.chunk and Array.window must get a positive size |
| [prelude.map.empty] | Provisional | compile error | Map.empty<K, V>() takes no arguments and gives an empty Map<K, V> |
| [prelude.ordering.compare] | Provisional | compile error | A compare function must give an Ordering |
| [prelude.nonzero.signature] | Provisional | compile error | NonZero.from<T> takes a T and gives Option<NonZero<T>> |
| [prelude.time.fields] | Approved | compile error | A time value must not be built or changed with record syntax or `...`; its fields are read only |
| [prelude.time.range] | Approved | defect | A time value or duration must stay inside Temporal's range and limits |
| [prelude.time.defect] | Approved | defect | A time operation must not be called where Temporal throws for a reason other than unreadable text |
| [prelude.duration.units] | Approved | compile error | Each Duration unit function must be called with an Int count and gives a Duration |
| [prelude.duration.add] | Approved | defect | Duration.add must not be given a duration with years, months or weeks |
| [prelude.instant.add] | Approved | defect | Instant.add must not be given a duration with years, months, weeks or days |
| [prelude.time.compare] | Provisional | defect | Duration.compare must not get durations with years, months or weeks unless they are equal unit by unit |

## Chapter 18. Testing

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [host.test.form] | Approved | compile error | A test must be declared only in a test file, and code outside test files must not import from one |
| [host.test.real_handlers] | Approved | compile error | A plain test must not put the host's real handlers in place |
| [host.test.check_required] | Approved | compile error | A test must contain a check |
| [host.test.no_match] | Approved | compile error | A test body can't contain `match` |
| [host.test.check_placement] | Provisional | compile error | A check statement may stand only directly in a test body or a suite case body |
| [host.test.suite_parameters] | Provisional | compile error | Every suite parameter must be used; one that isn't needed must be written _ |
| [host.test.expect_ordered] | Provisional | compile error | Expect.at_most and Expect.at_least take only types with built-in ordering |
| [host.test.generation] | Approved | compile error | A type after `any` must be a data type that can be generated: not an opaque type and not a type that holds function values |

## Chapter 19. Standard modules

| Rule | Status | Kind | Meaning |
|---|---|---|---|
| [host.console.no_fail] | Provisional | defect | A Console write error other than a closed pipe stops the program |
| [host.fs.lines] | Provisional | defect | Fs.read_line must not be called after Fs.close on the same ReadFile |
| [host.fs.write_handles] | Provisional | defect | Fs.write must not be called after Fs.close_write on the same WriteFile |
| [host.fs.handles] | Provisional | compile error | A program must not read the fields of ReadFile or WriteFile |
| [host.http.module] | Provisional | compile error | There is no @tero/http module; HTTP types come from @tero/host |
| [host.net.handles] | Provisional | defect | A Connection given to Net.start_tls must not be used again |
| [host.net.receive] | Provisional | defect | Net.receive must get a most of 1i or more |
| [host.bytes.integers] | Provisional | defect | Bytes.read_int and Bytes.from_int must get a size of 1, 2, 4 or 8, and from_int a value that fits |
| [host.random.range] | Provisional | defect | Random.int must get an end after start, and Random.bytes a count of 0 or more |
| [json.codec] | Provisional | compile error | Json.from_value and Json.to_value must not be used with a type that holds a function value, a Result or Unit |
| [json.codec.shape] | Provisional | compile error | A sum type with a variant field named type can't use the built-in JSON codec |
| [json.codec.opaque] | Provisional | compile error | Json.to_value and Json.decode must not decode an opaque type of another module |
