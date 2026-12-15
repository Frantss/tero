# 5. Names and scopes

Status: Open.

This chapter states which form each kind of name takes, how names are grouped, where a name is in scope, and which words are keywords. Chapter 3 gives the two forms of a name. Chapter 4 gives the import form.

## 5.1 The case of names

Status: Open.

[names.case.snake] **Approved.** These names are `snake_case`: values (names bound by `let`, by parameters and by patterns), functions, fields, operations, modules and handlers.

[names.case.pascal] **Approved.** These names are `PascalCase`: types, variants, capabilities and machines.

[names.case.productions] **Approved.** The grammar's name productions take the form of their kind:

```
type_name       = pascal_name .
variant_name    = pascal_name .
capability_name = pascal_name .
tag_name        = pascal_name .
field_name      = snake_name .
operation_name  = snake_name .
handler_name    = snake_name .
```

A tag is a type, so `tag_name` is a type name ([capabilities.tag.declare]). A machine's name is a `type_name`.

[names.case.enforced] **Approved.** A name in the wrong form for its kind is a compile error.

[names.case.state] **Draft.** A machine's state names are `PascalCase`. Forced by chapter 13: outside the machine a state is written like a variant of the machine's type, such as `OrderWorkflow.Paying { attempt }`.

[names.case.type_parameter] **Draft.** A type parameter, such as `T` in `Page<T>`, is `PascalCase`. Forced by [names.case.pascal]: a type parameter names a type.

[names.case.project] **Open.** Which form the text of the project's `name` takes.

[names.case.layer] **Draft.** A layer name is `PascalCase`. Forced by [modules.project.layer_type]: a layer is a variant of `Layer`.

[names.case.package] **Draft.** A package name is `snake_case`. Forced by `package_path` (4.3): the name after `@` is a `snake_name`.

```tero
// Valid
type Stage =
  | NotDue
  | Final { sent_on: Date };

fn first_stage() -> Stage {
  return Stage.NotDue;
}
```

```tero
// Invalid: [names.case.pascal]
type stage =
  | NotDue
  | Final { sent_on: Date };
```

```tero
// Invalid: [names.case.snake]
fn FirstStage() -> Stage {
  return Stage.NotDue;
}
```

## 5.2 Namespaces

Status: Draft.

[names.space.by_case] **Draft.** A `snake_case` name and a `PascalCase` name never collide, so the names of types and the names of values never clash. Forced by [names.case.snake], [names.case.pascal] and the two name forms in chapter 3, which never spell the same word.

[names.space.pascal_top] **Draft.** In one module, together with its imports and the prelude, a `PascalCase` top-level name refers to one declaration: one type, capability or machine. Forced by the qualified call form (chapter 7), whose qualifier can be a type, a capability or a machine: two declarations with one name make the call ambiguous.

[names.space.snake_top] **Draft.** In one module, together with its imports, a `snake_case` top-level name refers to one declaration: one free function, one handler or one constant ([bindings.constant.form]). Forced by principle 3 (no overloading) and by the bare use of both kinds of name.

[names.space.members] **Approved.** Some names belong to another declaration and are written after it with `.`:

| Name | Belongs to | Written |
|---|---|---|
| field | its record type | `invoice.amount` |
| variant | its sum type | `Stage.Final { sent_on }` |
| operation | its capability or machine | `Clock.instant()`, `OrderWorkflow.start(...)` |
| function in a type namespace | its type | `Invoice.days_overdue(invoice, today)` |
| state | its machine (outside the machine) | `OrderWorkflow.Paying { attempt }` |

See [types.variant.qualified].

[names.space.member_unique] **Draft.** In one record type the field names are distinct. In one sum type the variant names are distinct. In one capability the operation names are distinct. In one type namespace the function names are distinct. Forced by principle 3 (no overloading).

```tero
// Valid
let reminder = Option.Some { value: invoice };
```

```tero
// Invalid: [types.variant.qualified]
let reminder = Some { value: invoice };
```

## 5.3 Type namespaces for functions

Status: Open.

```
FunctionName = [ pascal_name "." ] snake_name .
```

See [functions.namespace.declare], [expressions.call.qualified], [expressions.call.bare], [expressions.call.no_dot_call], [functions.namespace.owner_module] and [functions.namespace.other_kinds].

```tero
// Valid
type Invoice = {
  id: InvoiceId,
  amount: Decimal,
};

fn Invoice.is_large(invoice: Invoice) -> Bool {
  return invoice.amount > 1_000.0d;
}

fn needs_review(invoice: Invoice) -> Bool {
  return Invoice.is_large(invoice);
}
```

```tero
// Invalid: [expressions.call.qualified]
fn needs_review(invoice: Invoice) -> Bool {
  return is_large(invoice);
}
```

```tero
// Invalid: [expressions.call.no_dot_call]
fn needs_review(invoice: Invoice) -> Bool {
  return invoice.is_large();
}
```

## 5.4 Scopes

Status: Draft.

[names.scope.module] **Approved.** The top-level declarations of every file of a module are in scope in each file of that module.

[names.scope.module_order] **Draft.** A top-level declaration is in scope in the whole module, before and after the place where it is declared. Forced by [modules.module.order] in chapter 4.

[names.scope.unknown] **Provisional.** A name that resolves to nothing is a compile error at the name: no declaration of the module, no name that the file imports, no local name and no prelude name gives it. A name that exists in another module, and isn't imported, is [prelude.no_import] instead.

See [prelude.no_import].

[names.scope.import_file] **Provisional.** An import brings its names into scope in its own file only. Another file of the same module must import the names it uses.

*Note:* which modules a file can import from is in chapter 4: visibility in 4.5, and `uses` and layers in 4.7. A module sees its children, its siblings and the siblings of its ancestors, as a block sees the names of outer blocks.

[names.scope.parameter] **Draft.** A function's parameters are in scope in its whole body. Forced by the function form (chapter 10): parameters are the only way a body gets its arguments.

[names.scope.let] **Provisional.** A name bound by a `let` statement inside a block is in scope from the next statement to the end of its block. It isn't in scope in its own value. A function value bound by `let` can't refer to its own name, so it can't call itself. A recursive function is written with `fn`. A top-level `let` declares a constant ([bindings.constant.form]), which is a top-level declaration: [names.scope.module] and [names.scope.module_order] apply to it.

[names.scope.block] **Draft.** A name bound inside a block isn't in scope after the block ends. Forced by the memory model (chapter 15): a value is freed when the scope that holds it ends.

[names.scope.arm] **Draft.** A name bound by a match arm's pattern is in scope only in that arm's guard and value. Forced by matching (chapter 9): in other arms the pattern didn't match, so the value doesn't exist.

See [expressions.function.capture].

[names.scope.function_value] **Approved.** A function value's parameters belong to that function value only. Two separate function values in one function can use the same parameter name.

[names.scope.handler_setup] **Approved.** The names a handler's setup binds with `let` are in scope in its operations and in its `cleanup` block.

[names.scope.handler_parameter] **Provisional.** A handler's parameters are in scope in its setup, its operations and its `cleanup` block.

[names.scope.machine_parameter] **Approved.** A machine's parameters are in scope only in its `initial` block.

[names.scope.machine_context] **Approved.** Inside a machine, `context` reads the machine's context anywhere.

[names.scope.state_field] **Approved.** Inside a state, the state's fields are read by bare name.

[names.scope.state_name] **Approved.** Inside a machine, its state names are bare, because they're declared in the same block. Outside it, a state is qualified by the machine's name, with its fields: `OrderWorkflow.Paying { attempt }`.

```tero
// Valid
fn overdue_ids(invoices: Array<Invoice>, today: Date) -> Array<InvoiceId> {
  return invoices
    |> Array.filter(%, (invoice) => Invoice.days_overdue(invoice, today) > 30i)
    |> Array.map(%, (invoice) => invoice.id);
}
```

```tero
// Invalid: [names.scope.block]
fn total(invoice: Invoice) -> Decimal {
  let with_tax = {
    let tax = invoice.amount * 0.2d;
    return invoice.amount + tax;
  };
  return with_tax + tax;
}
```

```tero
// Invalid: [names.scope.unknown]
fn total(count: Int) -> Int {
  return count + extra;
}
```

## 5.5 No shadowing

Status: Draft.

[names.shadow.none] **Approved.** A name means one thing in each scope of a function. A program must not bind a name that is already bound in the same function and in scope where it's bound, by `let`, by a pattern or as a parameter. This includes the function's parameters and names bound in enclosing blocks. Scopes that don't nest may bind the same name ([names.shadow.arms]).

See [names.scope.function_value].

[names.shadow.function_value] **Draft.** A function value's parameter can't take a name that is bound where the function value is written, such as a parameter or a `let` name of the enclosing function or of an enclosing function value. Forced by [names.shadow.none], which exempts only separate function values.

See [machines.on.no_shadow].

[names.shadow.top_level] **Provisional.** A program must not bind a local name, with `let`, a pattern or a parameter, that is the same as a top-level `snake_case` name in scope, such as a free function or a constant of the module, or an imported free function or constant. It's a compile error.

[names.shadow.arms] **Provisional.** Scopes that don't nest may bind the same name. These include separate arms of one match, separate `on` lines of one state, separate function values, and two separate matches in one function.

```tero
// Valid
fn same_customer(invoice: Invoice, invoices: Array<Invoice>) -> Array<Invoice> {
  let customer = invoice.customer;
  return Array.filter(invoices, (other) => other.customer == customer);
}
```

```tero
// Invalid: [names.shadow.none]
fn total(invoice: Invoice) -> Decimal {
  let amount = invoice.amount;
  let raised = {
    let amount = invoice.amount + 1.0d;
    return amount;
  };
  return amount + raised;
}
```

```tero
// Invalid: [names.shadow.function_value]
fn same_customer(invoice: Invoice, invoices: Array<Invoice>) -> Array<Invoice> {
  let customer = invoice.customer;
  return Array.filter(invoices, (invoice) => invoice.customer == customer);
}
```

## 5.6 Unused names

Status: Open.

[names.unused.binding] **Approved.** A name bound by a `let` statement inside a block or by a pattern that is never used is a compile error. A record pattern ignores the other fields with `...` (chapter 9).

*Note:* a record pattern ignores the fields it doesn't need with `...`, so it binds only the names it uses.

[names.unused.parameter] **Provisional.** A parameter of a function, a function value, a handler, a handler operation, a machine or a suite that is never used is a compile error. A parameter that isn't needed is written `_`.

[names.unused.top_level] **Open.** Whether a top-level declaration that is never used is a compile error.

*Note:* unused imports are [modules.import.unused] in chapter 4. Dropping a call's result is [bindings.block.drop] in chapter 8.

```tero
// Valid
fn label(invoice: Invoice) -> String {
  let Invoice { id, ... } = invoice;
  return "{id}";
}
```

```tero
// Invalid: [names.unused.binding]
fn label(invoice: Invoice) -> String {
  let days = 3i;
  return "{invoice.id}";
}
```

## 5.7 Keywords

Status: Draft.

[names.keyword.list] **Approved.** These words are keywords:

```
and      as       brand    catch    cleanup  effect   fail     fails
false    fn       from     handler  import   let      machine  match
needs    not      opaque   or       return   true     try      type
when     with
```

[names.keyword.else_for] **Provisional.** `else` and `for` are also keywords. `else` is a token of `TryExpr` ([failures.try.else]) and `for` of `WithStatement` and `WithBlock` ([capabilities.tag.install]).

[names.keyword.reserved] **Draft.** A keyword is reserved everywhere. A program can't use a keyword as a name. Forced by [names.keyword.contextual], [names.keyword.test_files] and [names.keyword.build_files], which make only the machine, test and build words contextual.

[names.keyword.after_dot] **Provisional.** A keyword can't be the name of a field or of a capability operation, in its declaration or after `.`. A function in a type's namespace is not an operation or a field, so the prelude's `NonZero.from`, `Date.from` and `Option.or` stay. Follows [names.keyword.reserved]: keywords are reserved everywhere.

*Note:* prelude names such as `Option`, `Unit` and `Never`, the entry point name `main`, and machine operations such as `start`, `send`, `wait`, `snapshot`, `done` and `run` are not keywords.

```tero
// Valid
let matched = Array.filter(invoices, (invoice) => Invoice.is_large(invoice));
```

```tero
// Invalid: [names.keyword.reserved]
let match = Array.filter(invoices, (invoice) => Invoice.is_large(invoice));
```

```tero
// Invalid: [names.keyword.after_dot]
type Invoice = { type: String };
```

## 5.8 Contextual keywords

Status: Provisional.

[names.keyword.contextual] **Approved.** These words are keywords only inside a `machine` block:

```
after    context  final    initial  on       reject   set      start
state    stay     work
```

[names.keyword.contextual_outside] **Approved.** Outside a `machine` block, a contextual keyword is an ordinary name. For example, `start` is an operation in `OrderWorkflow.start(...)`, and `state` is a field in `ended.state`.

[names.keyword.contextual_inside] **Approved.** Inside a `machine` block, the contextual keywords are reserved. A program can't bind one as a name there.

[names.keyword.contextual_field] **Provisional.** A contextual keyword can be read as a field after `.` inside a `machine` block: `context.state` reads the field `state`, because a dot after a value is always a field ([types.record.read]). Contextual keywords are ordinary names outside their block, and a dot gives them no other reading.

[names.keyword.test_files] **Provisional.** `test`, `integration`, `suite`, `check` and `any` are keywords only in test files ([host.test.form]). They are reserved there. In any other file they are ordinary names.

[names.keyword.build_files] **Provisional.** `project` and `module` are keywords only in `project.tero` and `mod.tero` ([modules.file.build]). They are reserved there. In any other file they are ordinary names.

```tero
// Valid
needs OrderWorkflow
fn outcome(order: Address<OrderWorkflow>) -> String {
  let ended = OrderWorkflow.done(order);
  let state = ended.state;
  return match state {
    OrderWorkflow.Delivered => "delivered",
    OrderWorkflow.Cancelled => "cancelled",
  };
}
```

```tero
// Invalid: [names.keyword.contextual_inside]
type CounterEvent =
  | Add { after: Int };

type CounterContext = {
  total: Int,
};

machine Counter() -> Machine<CounterContext, CounterEvent, Never> {
  initial {
    return CounterContext { total: 0i };
  }

  start state Counting {
    on CounterEvent.Add { after } => stay set { total: context.total + after };
  }
}
```