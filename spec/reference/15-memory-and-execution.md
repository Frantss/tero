# 15. Memory and execution

Status: Open.

This chapter states how values live in memory, how a program runs, and what a defect is. A program has no form that manages memory: every rule about memory binds the implementation or states what a program can't observe.

## 15.1 Values

Status: Approved.

See [types.value.immutable].

[memory.value.semantics] **Approved.** Values have value semantics. The language has no references. Whether a value is shared or copied is the implementation's choice. An implementation must not let a program observe it.

[memory.value.mutable] **Approved.** The only mutable state in a program is the state of a machine (chapter 13). Data declared in functions is immutable.

```tero
// Valid
fn raise(invoice: Invoice, amount: Decimal) -> Invoice {
  return Invoice { amount, ...invoice };
}
```

```tero
// Invalid: [types.value.immutable]
invoice.amount = 150.0d;
```

## 15.2 Allocation and scopes

Status: Provisional.

[memory.alloc.none] **Approved.** A program has no form that allocates or frees memory. An implementation allocates and frees all memory.

[memory.alloc.model] **Approved.** An implementation must manage memory without a heap allocator, a garbage collector or reference counting. Values live on data stacks that the implementation manages. Growing a value moves a pointer forward.

[memory.scope.free] **Approved.** A value lives until the scope that holds it ends. An implementation must then free its memory at once, with no pauses.

[memory.scope.return] **Approved.** An implementation must build a returned value directly in the caller's memory.

[memory.scope.lifetime] **Approved.** A program has no lifetime annotations and no lifetime errors. An implementation must accept every program that is valid by the other rules, whatever the way values flow between scopes. It borrows where it can and copies where it must ([memory.copy.invisible]).

[memory.scope.extent] **Provisional.** The scopes of [memory.scope.free] are activations, tasks and machine steps. An activation is one run of a function body, a function-value body, a handler operation, a handler's setup or a handler's cleanup. A machine step is the handling of one event by a machine ([machines.on.one_at_a_time]). A value lives until the activation, the task or the machine step that holds it ends. A block, a match arm and a `with` region are not scopes for this rule: their end doesn't end the life of a value. A scope of names (5.4) is not a scope for this rule, and [memory.reuse.in_place] lets an implementation reuse the memory of a value before its scope ends.

[memory.scope.captured] **Provisional.** A value captured by a function value lives as long as the function value that holds it, wherever that is: in data or in a machine. Follows [memory.scope.free]: a value lives as long as what holds it.

*Note:* The forms that [memory.alloc.none] excludes don't exist, so this section has no invalid example.

```tero
// Valid
let stage = {
  let days = Invoice.days_overdue(invoice, today);
  return Stage.for_days(days);
};
```

*Note:* `days` lives until the activation that runs this code ends, not until the end of the inner block. An implementation may reuse its memory sooner, because the value is never used again ([memory.reuse.in_place]).

## 15.3 Reuse and copies

Status: Open.

[memory.reuse.in_place] **Approved.** When a value is never used again, an implementation may reuse its memory in place for a new value. A program can't observe this.

[memory.copy.invisible] **Approved.** Copies that the implementation makes are invisible to the program.

[memory.copy.cost] **Open.** Whether an implementation has a limit on the copies it makes, so that a reader can tell what a line costs (principle 8).

```tero
// Valid
let overdue_ids = invoices
  |> Array.filter(%, (invoice) => Invoice.days_overdue(invoice, today) > 30i)
  |> Array.map(%, (invoice) => invoice.id);
```

*Note:* If `invoices` isn't used after the pipe, the implementation may reuse its memory for the filtered array.

## 15.4 Machine memory

Status: Provisional.

[memory.machine.region] **Approved.** Each machine has its own memory region. The machine's state and context live there. The region outlives the code that started the machine.

[memory.machine.transition] **Approved.** A transition builds the new state in the machine's region and drops the old state.

[memory.machine.copy] **Approved.** An event sent to a machine is copied into the machine's region. An answer is a snapshot of the state and the context, copied back to the code that asked.

[memory.machine.count] **Approved.** Machines start at run time. A program has no fixed limit on how many machines run.

[memory.machine.free] **Provisional.** The region of a machine that has reached a final state is freed when the `run()` region of the machine ends, not before: until then code that holds its address can still call `done` and `snapshot` ([machines.done.already_ended]). *Note:* an implementation may free less than the whole region earlier, if no program can tell.

```tero
// Valid
type CounterContext = {
  total: Int,
};

type CounterEvent =
  | Add { amount: Int };

machine Counter() -> Machine<CounterContext, CounterEvent, Never> {
  initial {
    return CounterContext { total: 0i };
  }

  start state Counting {
    on CounterEvent.Add { amount } => stay set { total: context.total + amount };
  }
}
```

## 15.5 Task memory

Status: Approved.

See [tasks.memory.separate] and [tasks.parallel].

```tero
// Valid
needs Suppliers, Tasks
fn price_all(product: ProductId, suppliers: Array<SupplierId>) -> Array<Result<Decimal, SupplierFailure>> {
  return Tasks.all(suppliers, 3i, (supplier) => catch Suppliers.price(product, supplier));
}
```

*Note:* Each task gets its own copy of `product`.

## 15.6 Calls and recursion

Status: Open.

See [functions.recursion.stack], [functions.tail.guaranteed], [functions.tail.position], [functions.tail.marked], [functions.tail.handlers] and [functions.tail.function_values].

```tero
// Valid
fn sum_to(remaining: Int, total: Int) -> Int {
  return match remaining {
    ..=0i => total,
    _ => sum_to(remaining - 1i, total + remaining),
  };
}
```

```tero
// Valid
fn factorial(count: Int) -> Int {
  return match count {
    ..=1i => 1i,
    _ => count * factorial(count - 1i),
  };
}
```

*Note:* `sum_to` runs in constant stack space. `factorial` isn't tail recursive and uses stack space for each call.

## 15.7 Evaluation

Status: Draft.

[memory.eval.statements] **Draft.** The statements of a block run top to bottom. Each one finishes before the next one starts. Forced by: `with handler();` covers the rest of the enclosing block (chapter 11).

See [expressions.order.pipe], [matching.arm.order], [expressions.order.operands], [expressions.logic.short_circuit] and [matching.guard.effects].

```tero
// Valid
needs Clock, Suppliers, Tasks
fn fetch_prices(requests: Array<QuoteRequest>) -> PriceReport {
  return requests
    |> Tasks.all(%, 5i, (request) => quote(request))
    |> PriceReport.from(%);
}
```

*Note:* `PriceReport.from` runs after every task that `Tasks.all` started has ended.

## 15.8 Defects

Status: Open.

[memory.defect.definition] **Approved.** A defect is a bug or exhausted resources, such as integer overflow, running out of memory or running out of stack. A defect stops the whole program, including a defect in a task or in a machine transition, except as [host.defect.request] states. A defect isn't listed in signatures.

[memory.defect.unhandled] **Approved.** Ordinary code can't handle or contain a defect. A program has no form that catches one.

[memory.defect.overflow] **Approved.** An operation on Int whose exact result is outside the 64-bit signed range is a defect. This includes `+`, `-`, `*`, `/` and unary `-`.

[memory.defect.memory] **Approved.** Running out of memory is a defect.

See [functions.recursion.stack].

[memory.defect.proven] **Provisional.** An overflow is a compile error only in the value of a top-level constant, because an implementation works out that value while compiling ([bindings.constant.value], [bindings.constant.compile_time]). Anywhere else an overflow is a defect only when the program evaluates the operation ([memory.defect.overflow]). An implementation must not report it at compile time, whatever it can prove. An operation that the program doesn't evaluate is not a defect.

See [expressions.arithmetic.float], [types.decimal.precision] and [expressions.arithmetic.int_division].

[memory.defect.report] **Open.** What an implementation reports when a defect stops the program, and the exit status the program gives.

See [capabilities.cleanup.defect].

[memory.defect.explicit] **Provisional.** A program may call `Never.unreachable(reason: String) -> Never` to mark a state it knows is impossible. Evaluating the call is a defect. The call does not return. An implementation must stop the program and report this rule, the exact value of `reason` and the source position of the call. If the implementation evaluates the call in a constant, it's a compile error ([bindings.constant.compile_time]).

```tero
// Valid
fn safe_factorial() -> Int {
  return factorial(20i);
}
```

```tero
// Invalid: [memory.defect.overflow]
fn too_large_factorial() -> Int {
  return factorial(21i);
}
```

*Note:* The second example compiles, even if an implementation can prove that the call overflows ([memory.defect.proven]). It stops the program at run time, because 21! is larger than the largest Int. `factorial` is defined in 15.6.

```tero
// Valid
fn first_id(ids: Array<Int>) -> Int {
  return match Array.get(ids, 0i) {
    Option.Some { value } => value,
    Option.None => Never.unreachable("expected at least one id"),
  };
}
```

```tero
// Invalid: [bindings.constant.compile_time]
let missing_id = Never.unreachable("missing id");
```

*Note:* The reference compiler outputs C and guarantees tail calls with clang's `musttail`. This is not normative.