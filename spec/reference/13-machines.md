# 13. Machines

Status: Open.

A machine is the only mutable state in a program. Its state is an immutable value that each transition replaces. This chapter states how a machine is declared (13.1 to 13.10) and how code uses one (13.11 to 13.15). Concurrency is in chapter 14.

The examples in this chapter use these declarations. The functions `place_order` and `outcome` are in 13.12. Examples that show one state or one line are parts of these machines.

```tero
type OrderId = brand String;

type PaymentFailure =
  | Declined
  | Unreachable;

effect Payments {
  fails PaymentFailure
  charge(order_id: OrderId) -> Unit;
}

type Email = {
  to: String,
  body: String,
};

type MailFailure =
  | Rejected { reason: String }
  | Unreachable;

effect Mailer {
  fails MailFailure
  send(email: Email) -> Unit;
}

type TurnstileEvent =
  | Coin
  | Push;

type TurnstileContext = {
  passes: Int,
};

machine Turnstile() -> Machine<TurnstileContext, TurnstileEvent, Never> {
  initial {
    return TurnstileContext { passes: 0i };
  }

  start state Locked {
    on TurnstileEvent.Coin => Unlocked;
    on TurnstileEvent.Push => stay;
  }

  state Unlocked {
    on TurnstileEvent.Coin => stay;
    on TurnstileEvent.Push => Locked set { passes: context.passes + 1i };
  }
}

type LampEvent =
  | Toggle;

machine Lamp() -> Machine<Unit, LampEvent, Never> {
  start state Dark {
    on LampEvent.Toggle => Lit;
  }

  state Lit {
    on LampEvent.Toggle => Dark;
  }
}

type OrderContext = {
  order_id: OrderId,
  retry_delay: Duration,
};

type OrderEvent =
  | Pay
  | Ship
  | Deliver
  | Cancel;

type OrderRejection =
  | NotPaid
  | NotShipped
  | AlreadyShipped;

needs Clock, Payments
machine OrderWorkflow(order_id: OrderId, retry_delay: Duration) -> Machine<OrderContext, OrderEvent, OrderRejection> {
  initial {
    return OrderContext { order_id, retry_delay };
  }

  start state Created {
    on OrderEvent.Pay => Paying { attempt: 1i };
    on OrderEvent.Ship | OrderEvent.Deliver => reject OrderRejection.NotPaid;
    on OrderEvent.Cancel => Cancelled;
  }

  state Paying { attempt: Int } {
    work catch Payments.charge(context.order_id) {
      Result.Ok { ... } => Paid,
      Result.Err { error: PaymentFailure.Declined | PaymentFailure.Unreachable } when attempt <= 3i => WaitingToRetry { attempt },
      Result.Err { error: PaymentFailure.Declined | PaymentFailure.Unreachable } => Cancelled,
    }
    on OrderEvent.Pay => stay;
    on OrderEvent.Ship | OrderEvent.Deliver => reject OrderRejection.NotPaid;
    on OrderEvent.Cancel => Cancelled;
  }

  state WaitingToRetry { attempt: Int } {
    after context.retry_delay => Paying { attempt: attempt + 1i };
    on OrderEvent.Pay when attempt <= 3i => Paying { attempt: attempt + 1i };
    on OrderEvent.Pay => stay;
    on OrderEvent.Ship | OrderEvent.Deliver => reject OrderRejection.NotPaid;
    on OrderEvent.Cancel => Cancelled;
  }

  state Paid {
    on OrderEvent.Pay => stay;
    on OrderEvent.Ship => Shipped;
    on OrderEvent.Deliver => reject OrderRejection.NotShipped;
    on OrderEvent.Cancel => Cancelled;
  }

  state Shipped {
    on OrderEvent.Pay | OrderEvent.Ship => stay;
    on OrderEvent.Deliver => Delivered;
    on OrderEvent.Cancel => reject OrderRejection.AlreadyShipped;
  }

  final state Delivered;
  final state Cancelled;
}

type OutboxContext = {
  waiting: Array<Email>,
};

type OutboxEvent =
  | Queue { email: Email };

needs Mailer
machine Outbox() -> Machine<OutboxContext, OutboxEvent, Never> {
  initial {
    return OutboxContext { waiting: [] };
  }

  start state Idle {
    on OutboxEvent.Queue { email } => Sending { email };
  }

  state Sending { email: Email } {
    work catch Mailer.send(email) {
      Result.Ok { ... } | Result.Err { error: MailFailure.Rejected { ... } | MailFailure.Unreachable } => match context.waiting {
        [next, ...rest] => Sending { email: next } set { waiting: rest },
        [] => Idle,
      },
    }
    on OutboxEvent.Queue { email: queued } => stay set { waiting: [...context.waiting, queued] };
  }
}
```

## 13.1 Declaration

Status: Draft.

```
MachineDecl = [ NeedsLine ] "machine" type_name "(" [ ParameterList ] ")" "->" MachineType MachineBody .
MachineType = "Machine" "<" Type "," Type "," Type ">" .
MachineBody = "{" [ Initial ] State { State } "}" .
```

`NeedsLine` and `ParameterList` are defined in chapter 10. `Type` is defined in chapter 6.

[machines.decl.form] **Approved.** A machine is declared with `machine`, a PascalCase name, a parameter list and the type `Machine<Context, Event, Rejection>`. The body holds an optional `initial` block and the machine's states.

See [lexical.end.block_declaration].

[machines.decl.context_type] **Approved.** The context type is a record type. A machine with no context has the context type Unit.

[machines.decl.rejection_type] **Draft.** The rejection type must be a sum type or Never. A machine whose rejection type is Never can't reject. Forced by: a rejection reaches `wait` as a failure ([machines.wait_event.rejection]), and only sum types can be failed with (chapter 12).

[machines.decl.event_type] **Provisional.** A machine's event type must be a sum type.

[machines.decl.generic] **Provisional.** A machine takes no type parameters. A generic context and generic events complicate snapshot types. Revisit when they are needed.

[machines.decl.needs] **Approved.** The `needs` line above a machine lists the capabilities that its work (13.7) and its timers (13.8) use.

[machines.decl.needs_exact] **Draft.** Work or a timer that uses a capability not in the machine's `needs` line is a compile error, and so is a listed capability that no work or timer uses. Forced by: the rule for function signatures (chapter 11) applied to the `needs` line of a machine.

[machines.decl.no_fails] **Draft.** A `fails` line above a machine is a compile error. Forced by: a machine can't fail ([machines.transition.no_fail]).

```tero
// Valid
machine Lamp() -> Machine<Unit, LampEvent, Never> {
  start state Dark {
    on LampEvent.Toggle => Lit;
  }

  state Lit {
    on LampEvent.Toggle => Dark;
  }
}
```

```tero
// Invalid: [machines.decl.no_fails]
fails PaymentFailure
machine Lamp() -> Machine<Unit, LampEvent, Never> {
  start state Dark {
    on LampEvent.Toggle => Lit;
  }

  state Lit {
    on LampEvent.Toggle => Dark;
  }
}
```

```tero
// Invalid: [machines.decl.needs_exact]
needs Mailer
machine Lamp() -> Machine<Unit, LampEvent, Never> {
  start state Dark {
    on LampEvent.Toggle => Lit;
  }

  state Lit {
    on LampEvent.Toggle => Dark;
  }
}
```

```tero
// Invalid: [machines.decl.generic]
machine Counter<T>() -> Machine<Unit, Unit, Never> {
  start state Idle;
}
```

## 13.2 Context and initial

Status: Draft.

```
Initial = "initial" Block .
```

`Block` is defined in chapter 8.

[machines.initial.returns] **Approved.** `initial { ... }` reads the machine's parameters and returns the context.

[machines.initial.pure] **Approved.** `initial` is pure. It uses no capabilities and can't fail.

See [names.scope.machine_parameter].

[machines.initial.omitted] **Approved.** A machine with no context leaves out `initial`, and its context type is Unit.

[machines.initial.required] **Approved.** A machine with parameters and no `initial` is a compile error.

[machines.initial.context_required] **Draft.** A machine whose context type isn't Unit must have `initial`. Forced by: only `initial` makes the context.

[machines.initial.unit] **Provisional.** A machine whose context type is Unit has no `initial` block: an `initial` there is a compile error at the `initial`. A machine whose context type is Unit and that has parameters is a compile error too, because the parameters are read only in `initial` ([names.scope.machine_parameter]) and such a machine has none.

[machines.context.read] **Approved.** Inside the machine's states, `context.field` reads a field of the current context.

[machines.context.not_in_initial] **Draft.** `context` can't be used in `initial`. Forced by: `initial` makes the context, so no context exists while it runs.

```tero
// Valid
type TimerEvent =
  | Begin
  | Halt;

type TimerContext = {
  limit: Duration,
};

needs Clock
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    return TimerContext { limit };
  }

  start state Idle {
    on TimerEvent.Begin => Running;
    on TimerEvent.Halt => stay;
  }

  state Running {
    after context.limit => Idle;
    on TimerEvent.Begin => stay;
    on TimerEvent.Halt => Idle;
  }
}
```

```tero
// Invalid: [names.scope.machine_parameter]
needs Clock
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    return TimerContext { limit };
  }

  start state Idle {
    on TimerEvent.Begin => Running;
    on TimerEvent.Halt => stay;
  }

  state Running {
    after limit => Idle;
    on TimerEvent.Begin => stay;
    on TimerEvent.Halt => Idle;
  }
}
```

```tero
// Invalid: [machines.initial.required]
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  start state Idle {
    on TimerEvent.Begin | TimerEvent.Halt => stay;
  }
}
```

```tero
// Invalid: [machines.initial.unit]
type LightEvent =
  | Switch;

machine Light() -> Machine<Unit, LightEvent, Never> {
  initial {
    let _ = 0i;
  }

  start state Off {
    on LightEvent.Switch => stay;
  }
}
```

```tero
// Invalid: [machines.initial.unit]
type LightEvent =
  | Switch;

machine Light(level: Int) -> Machine<Unit, LightEvent, Never> {
  start state Off {
    on LightEvent.Switch => stay;
  }
}
```

## 13.3 States

Status: Draft.

```
State       = StartState | PlainState | FinalState .
StartState  = "start" "state" type_name StateBody .
PlainState  = "state" type_name [ StateFields ] StateBody .
FinalState  = "final" "state" type_name ";" .
StateFields = "{" FieldDecl { "," FieldDecl } [ "," ] "}" .
StateBody   = "{" [ Work ] { After } { On } "}" .
```

`FieldDecl` is defined in chapter 6. `Work` is in 13.7, `After` in 13.8 and `On` in 13.4.

[machines.state.block] **Approved.** Each state that isn't final is one block. The block lists what the state does with every event.

[machines.state.start] **Approved.** `start state Name { ... }` marks the state the machine starts in. A start state has no fields.

[machines.state.start_one] **Draft.** A machine must have exactly one start state. Forced by: a machine starts in one state.

[machines.state.fields] **Approved.** State fields belong to one state. The transition that enters the state gives them. They don't change while the machine is in that state. Data that changes while work runs belongs in the context.

See [names.scope.state_field].

[machines.state.final] **Approved.** `final state Name;` marks a state that ends the machine. A final state has no fields and no block, and takes no events.

[machines.state.final_optional] **Approved.** A machine may have no final state.

[machines.state.unique] **Draft.** Two states of one machine with the same name are a compile error. Forced by: state names are bare inside the machine ([names.scope.state_name]), so a name must mean one state.

[machines.state.unreachable] **Provisional.** A state that can't be reached from the start state is a compile error at that state, and the message names it. A state is reached when the target of an `on` line, an `after` line or a work arm of a reached state names it. A final state is a state like any other: one that no reached state names is unreachable. A state that only unreachable states name is unreachable. `stay` and `reject` reach no new state.

[machines.state.item_order] **Provisional.** The items of a state come in a fixed order: the `work` items first, then the `after` lines, then the `on` lines. Any other order is a compile error at the first item that is out of place, and the message says where the item must go. The order of several `on` lines among themselves, and of several `after` lines, is as written.

```tero
// Valid
state Paying { attempt: Int } {
  work catch Payments.charge(context.order_id) {
    Result.Ok { ... } => Paid,
    Result.Err { error: PaymentFailure.Declined | PaymentFailure.Unreachable } when attempt <= 3i => WaitingToRetry { attempt },
    Result.Err { error: PaymentFailure.Declined | PaymentFailure.Unreachable } => Cancelled,
  }
  on OrderEvent.Pay => stay;
  on OrderEvent.Ship | OrderEvent.Deliver => reject OrderRejection.NotPaid;
  on OrderEvent.Cancel => Cancelled;
}
```

```tero
// Invalid: [machines.state.start]
start state Paying { attempt: Int } {
  on OrderEvent.Pay => stay;
  on OrderEvent.Ship | OrderEvent.Deliver => reject OrderRejection.NotPaid;
  on OrderEvent.Cancel => Cancelled;
}
```

```tero
// Invalid: [machines.state.final]
final state Delivered {
  on OrderEvent.Cancel => reject OrderRejection.AlreadyShipped;
}
```

```tero
// Invalid: [machines.state.unreachable]
needs Clock
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    return TimerContext { limit };
  }

  start state Idle {
    on TimerEvent.Begin => Running;
    on TimerEvent.Halt => stay;
  }

  state Running {
    after context.limit => Idle;
    on TimerEvent.Begin => stay;
    on TimerEvent.Halt => Idle;
  }

  state Paused {
    on TimerEvent.Begin => Running;
    on TimerEvent.Halt => Idle;
  }
}
```

```tero
// Invalid: [machines.state.item_order]
needs Clock
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    return TimerContext { limit };
  }

  start state Idle {
    on TimerEvent.Begin => Running;
    on TimerEvent.Halt => stay;
  }

  state Running {
    on TimerEvent.Begin => stay;
    after context.limit => Idle;
    on TimerEvent.Halt => Idle;
  }
}
```

## 13.4 Handling events

Status: Draft.

```
On = "on" Pattern [ "when" Expression ] "=>" Outcome ";" .
```

`Pattern` is defined in chapter 9. `Outcome` is in 13.5.

[machines.on.form] **Approved.** `on Pattern => Outcome;` handles the events that match the pattern. `|` joins events, as an or-pattern. A pattern may bind the event's fields: `on OutboxEvent.Queue { email } => Sending { email };`.

[machines.on.when] **Approved.** `when` adds a condition to an `on` line.

[machines.on.order] **Approved.** The `on` lines of a state are tried top to bottom. The first line that matches wins.

[machines.on.cover] **Approved.** Each state that isn't final must handle every event. It's a compile error if an event matches no `on` line without `when`. A line with `when` never counts toward covering an event.

[machines.on.explicit] **Approved.** An event is ignored only by a line that says so, with `stay`. No event is ignored implicitly.

[machines.on.no_shadow] **Draft.** A name bound by the pattern of an `on` line or a work arm must not be the same as a field of the state. Forced by: no shadowing (chapter 8).

[machines.on.unreachable] **Provisional.** An `on` line whose events are all covered by earlier lines without `when` in the same state is a compile error.

[machines.on.one_at_a_time] **Approved.** A machine handles events one at a time, in arrival order. An event is copied into the machine's memory.

```tero
// Valid
state Sending { email: Email } {
  work catch Mailer.send(email) {
    Result.Ok { ... } | Result.Err { error: MailFailure.Rejected { ... } | MailFailure.Unreachable } => Idle,
  }
  on OutboxEvent.Queue { email: queued } => stay set { waiting: [...context.waiting, queued] };
}
```

```tero
// Invalid: [machines.on.cover]
start state Locked {
  on TurnstileEvent.Coin => Unlocked;
}
```

```tero
// Invalid: [machines.on.cover]
start state Locked {
  on TurnstileEvent.Coin => Unlocked;
  on TurnstileEvent.Push when context.passes > 0i => stay;
}
```

```tero
// Invalid: [machines.on.no_shadow]
state Sending { email: Email } {
  work catch Mailer.send(email) {
    Result.Ok { ... } | Result.Err { error: MailFailure.Rejected { ... } | MailFailure.Unreachable } => Idle,
  }
  on OutboxEvent.Queue { email } => stay set { waiting: [...context.waiting, email] };
}
```

## 13.5 Outcomes: targets, stay, set and reject

Status: Draft.

```
Outcome    = Transition | Rejection | MatchExpr .
Transition = ( Target | "stay" ) [ SetClause ] .
Target     = type_name [ "{" FieldInit { "," FieldInit } [ "," ] "}" ] .
SetClause  = "set" "{" FieldInit { "," FieldInit } [ "," ] "}" .
Rejection  = "reject" Expression .
```

`FieldInit` is defined in chapter 6, with the record forms.

[machines.target.enter] **Approved.** A target names the next state and gives its fields: `Paying { attempt: 1i }`. A field whose value has the same name is written once, as in a record: `WaitingToRetry { attempt }`.

[machines.target.fields] **Draft.** A target must give every field of its state, and no other field. A state with no fields is named alone: `Paid`. Forced by: the transition that enters a state gives its fields ([machines.state.fields]), with the record rules of chapter 6.

[machines.target.reenter] **Approved.** Naming a state leaves the current state and enters the named state. This is so even when it's the same state with the same data.

[machines.target.expression] **Approved.** A transition is an expression, so it can be the value of a `match` arm: `[next, ...rest] => Sending { email: next } set { waiting: rest },`.

[machines.target.type] **Provisional.** A transition is its own kind of expression: a target or `stay`, each with an optional `set`, or a rejection with `reject`. A transition can appear only as the right side of an `on` line, an `after` line or a work arm, and as the value of an arm of a `match` that stands there. A transition anywhere else is a compile error.

[machines.outcome.match] **Provisional.** The right side of an `on` line, an `after` line or a work arm may be a `match` whose arms give transitions. A target, `stay` and `reject` can each be the value of such an arm, within the limits of [machines.reject.events_only].

[machines.stay.keeps] **Approved.** `stay` keeps the state, its fields and any running work.

[machines.stay.timers] **Approved.** `stay` keeps running timers. It doesn't restart them.

[machines.outcome.stay_after_result] **Provisional.** `stay` is allowed in a work arm and on an `after` line. It keeps the state, its fields and its other running work and timers ([machines.stay.keeps]). The work that finished, or the timer that passed, isn't started again.

[machines.set.form] **Approved.** `set { field: value }` after a target or after `stay` changes only the listed context fields. The other context fields keep their values.

[machines.set.fields] **Draft.** Each field in `set` must be a field of the context, must appear once, and must get a value of that field's type. Forced by: the context is a record ([machines.decl.context_type]), with the record rules of chapter 6.

[machines.reject.form] **Approved.** `reject Value` refuses an event with a typed reason. The machine stays where it was.

[machines.reject.no_set] **Draft.** `reject` takes no `set`. The context, the state, its fields and its running work don't change. Forced by: the machine stays where it was ([machines.reject.form]).

[machines.reject.type] **Draft.** The value after `reject` must have the machine's rejection type. Forced by: `Machine<Context, Event, Rejection>` names the type of rejections ([machines.decl.form]).

[machines.reject.who_sees] **Approved.** Code that waits for the event with `wait` gets the rejection as a failure ([machines.wait_event.rejection]). Code that only sent the event doesn't see it.

[machines.reject.events_only] **Draft.** `reject` can appear only on an `on` line. Forced by: a rejection refuses an event, and work results and timers aren't events.

```tero
// Valid
on OrderEvent.Pay when attempt <= 3i => Paying { attempt: attempt + 1i };
```

```tero
// Valid
on OutboxEvent.Queue { email: queued } => stay set { waiting: [...context.waiting, queued] };
```

```tero
// Invalid: [machines.target.fields]
on OrderEvent.Pay => Paying;
```

```tero
// Invalid: [machines.set.fields]
on TurnstileEvent.Push => Locked set { count: context.passes + 1i };
```

```tero
// Invalid: [machines.reject.type]
machine Lamp() -> Machine<Unit, LampEvent, Never> {
  start state Dark {
    on LampEvent.Toggle => reject OrderRejection.NotPaid;
  }
}
```

```tero
// Invalid: [machines.reject.no_set]
on OrderEvent.Deliver => reject OrderRejection.NotShipped set { retry_delay: Duration.seconds(1i) };
```

## 13.6 Transitions are pure

Status: Approved.

[machines.transition.pure] **Approved.** A transition is pure. `initial`, `on` lines, `when` conditions, `set` values, work arms and `after` durations use no capabilities. The call after `work catch` is the only capability call in a machine (13.7).

[machines.transition.no_fail] **Approved.** A machine can't fail. Its outcomes are states. `try` and `fail` in a machine are a compile error.

See [capabilities.lambda.escape].

```tero
// Valid
on TurnstileEvent.Push => Locked set { passes: context.passes + 1i };
```

```tero
// Invalid: [machines.transition.pure]
type VisitEvent =
  | Visit;

type VisitContext = {
  last_visit: Instant,
};

machine Visits(first_visit: Instant) -> Machine<VisitContext, VisitEvent, Never> {
  initial {
    return VisitContext { last_visit: first_visit };
  }

  start state Open {
    on VisitEvent.Visit => stay set { last_visit: Clock.instant() };
  }
}
```

```tero
// Invalid: [machines.transition.no_fail]
on OrderEvent.Pay => fail PaymentFailure.Declined;
```

## 13.7 Work

Status: Provisional.

```
Work = "work" "catch" Call "{" Arm { "," Arm } [ "," ] "}" .
```

`Call` is defined in chapter 7 and `Arm` in chapter 9.

[machines.work.start] **Approved.** `work catch call { arms }` starts the call when the machine enters the state.

[machines.work.capability] **Approved.** The call is a call to a capability operation. Its arguments may read the state's fields and the context.

[machines.work.catch] **Approved.** Work always uses `catch`. Work without `catch` is a compile error.

[machines.work.arms] **Approved.** The arms match the call's Result and give the next transition. The arms must cover every case, as a `match` must (chapter 9). A failure comes back as data.

[machines.work.only_effects] **Approved.** Work and timers are the only way a machine causes effects.

[machines.work.handlers] **Approved.** Work and timers use the handlers in place in the region of the machine's `run()` (13.11), including the clock. A fake clock drives timers in tests.

[machines.work.catch_kinds] **Provisional.** Work always uses plain `catch`. `catch<...>` in work is a compile error.

[machines.work.count] **Provisional.** A state has at most one `work` item. A second `work` item in a state, and any one after it, is a compile error at that item.

[machines.work.cant_fail] **Provisional.** Work may run a call that can't fail. It still uses `catch`. The Result's error type is Never, so the arms are only a `Result.Ok` arm. A `Result.Err` arm there is a compile error.

[machines.work.machines] **Provisional.** A machine's work may call the operations of other machines. A machine whose `needs` line lists its own machine is a compile error, and so is a work call to an operation of its own machine: work never calls its own machine's operations. *Note:* the owner adopted this for now. Machines that call each other in a cycle, and machines started from work, are to be revisited.

[machines.work.ordering] **Provisional.** A work result or a timer that finishes is queued as an event, behind the events already in the queue. Results and timers are queued in the order they finish.

```tero
// Valid
state Paying { attempt: Int } {
  work catch Payments.charge(context.order_id) {
    Result.Ok { ... } => Paid,
    Result.Err { error: PaymentFailure.Declined } => Cancelled,
    Result.Err { error: PaymentFailure.Unreachable } => WaitingToRetry { attempt },
  }
  on OrderEvent.Pay => stay;
  on OrderEvent.Ship | OrderEvent.Deliver => reject OrderRejection.NotPaid;
  on OrderEvent.Cancel => Cancelled;
}
```

```tero
// Invalid: [machines.work.catch]
work Payments.charge(context.order_id) {
  Result.Ok { ... } => Paid,
  Result.Err { error: PaymentFailure.Declined | PaymentFailure.Unreachable } => Cancelled,
}
```

```tero
// Invalid: [machines.work.arms]
work catch Payments.charge(context.order_id) {
  Result.Ok { ... } => Paid,
}
```

```tero
// Invalid: [machines.work.count]
type MailEvent =
  | Sent;

type MailFailure =
  | Refused;

effect Mail {
  fails MailFailure
  send(to: String) -> Unit;
}

needs Mail
machine Mailer() -> Machine<Unit, MailEvent, Never> {
  start state Sending {
    work catch Mail.send("ada@example.com") {
      Result.Ok { ... } => Done,
      Result.Err { error: MailFailure.Refused } => Done,
    }
    work catch Mail.send("grace@example.com") {
      Result.Ok { ... } => Done,
      Result.Err { error: MailFailure.Refused } => Done,
    }
    on MailEvent.Sent => stay;
  }

  final state Done;
}
```

```tero
// Valid
// main prints "1"
from "@tero/host" import { Console, native_console };

type PingEvent =
  | Ping;

type CounterContext = {
  count: Int,
};

machine Counter() -> Machine<CounterContext, PingEvent, Never> {
  initial {
    return CounterContext { count: 0i };
  }

  start state Counting {
    on PingEvent.Ping => stay set { count: context.count + 1i };
  }
}

type PingerContext = {
  target: Address<Counter>,
};

needs Counter
machine Pinger(target: Address<Counter>) -> Machine<PingerContext, PingEvent, Never> {
  initial {
    return PingerContext { target };
  }

  start state Sending {
    work catch Counter.send(context.target, PingEvent.Ping) {
      Result.Ok { ... } => Done,
      Result.Err { error: MachineEnded.Ended } => Done,
    }
    on PingEvent.Ping => stay;
  }

  final state Done;
}

fn main() -> ExitCode {
  with native_console();
  with Counter.run();
  with Pinger.run();
  let counter = Counter.start();
  let pinger = Pinger.start(counter);
  let _ = Pinger.done(pinger);
  let seen = catch Counter.snapshot(counter);
  let shown = match seen {
    Result.Ok { value } => "{value.context.count}",
    Result.Err { error: MachineEnded.Ended } => "ended",
  };
  Console.print(shown);
  return ExitCode.Success;
}
```

```tero
// Invalid: [machines.work.machines]
type PingEvent =
  | Ping;

needs Counter
machine Counter() -> Machine<Unit, PingEvent, Never> {
  start state Counting {
    on PingEvent.Ping => stay;
  }
}
```

## 13.8 Timers

Status: Provisional.

```
After = "after" Expression "=>" Outcome ";" .
```

[machines.after.start] **Approved.** `after duration => Outcome;` starts a timer when the machine enters the state. When the duration passes, the outcome is taken.

[machines.after.duration] **Approved.** The duration has the type Duration. It can read the state's fields and the context. It's computed once, on entering the state.

[machines.after.clock] **Approved.** A timer waits through the `Clock` handler in place in the region of the machine's `run()` ([machines.work.handlers]). A machine with an `after` line lists `Clock` in its `needs` line. A fake clock drives timers in tests ([host.test.fake_clock]).

[machines.after.steady] **Approved.** A timer measures steady time. A change to the wall clock doesn't move it ([host.clock.steady]).

See [host.clock.exact_duration].

[machines.after.several] **Approved.** A state can have several `after` lines.

[machines.after.fixed_time] **Approved.** A machine has no form for a fixed time. The code that starts the machine or sends the event turns a fixed time into a duration.

[machines.after.same_moment] **Provisional.** When two or more timers of one state pass at the same moment, the outcome of the `after` line written first is taken. The others are cancelled with the state.

[machines.after.not_positive] **Provisional.** An `after` timer whose duration is zero or negative fires at once, after the events that were in the machine's queue when the state was entered have been handled. It reads no clock. See [host.clock.not_positive].

```tero
// Valid
state WaitingToRetry { attempt: Int } {
  after context.retry_delay => Paying { attempt: attempt + 1i };
  on OrderEvent.Pay when attempt <= 3i => Paying { attempt: attempt + 1i };
  on OrderEvent.Pay => stay;
  on OrderEvent.Ship | OrderEvent.Deliver => reject OrderRejection.NotPaid;
  on OrderEvent.Cancel => Cancelled;
}
```

```tero
// Invalid: [machines.after.duration]
after 5i => Paying { attempt: attempt + 1i };
```

```tero
// Valid
// main prints "running idle"
from "@tero/host" import { Clock, Console, native_clock, native_console };

type TimerEvent =
  | Begin
  | Halt;

type TimerContext = {
  limit: Duration,
};

needs Clock
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    return TimerContext { limit };
  }

  start state Idle {
    on TimerEvent.Begin => Running;
    on TimerEvent.Halt => stay;
  }

  state Running {
    after context.limit => Idle;
    on TimerEvent.Begin => stay;
    on TimerEvent.Halt => Idle;
  }
}

fn state_name(snapshot: Snapshot<Timer>) -> String {
  return match snapshot.state {
    Timer.Idle => "idle",
    Timer.Running => "running",
  };
}

needs Timer
fails MachineEnded
fn begin_and_look(timer: Address<Timer>) -> String {
  let first = try Timer.wait(timer, TimerEvent.Begin);
  let later = try Timer.snapshot(timer);
  let before = state_name(first);
  let after = state_name(later);
  return "{before} {after}";
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Timer.run();
  let timer = Timer.start(Duration.seconds(0i));
  let text = catch begin_and_look(timer);
  let shown = match text {
    Result.Ok { value } => value,
    Result.Err { error: MachineEnded.Ended } => "ended",
  };
  Console.print(shown);
  return ExitCode.Success;
}
```

```tero
// Valid
// main prints "short"
from "@tero/host" import { Clock, Console, native_clock, native_console };

type RaceEvent =
  | Go;

type RaceContext = {
  delay: Duration,
};

needs Clock
machine Race(delay: Duration) -> Machine<RaceContext, RaceEvent, Never> {
  initial {
    return RaceContext { delay };
  }

  start state Racing {
    after context.delay => Short;
    after context.delay => Long;
    on RaceEvent.Go => stay;
  }

  final state Short;
  final state Long;
}

needs Race
fn finish(race: Address<Race>) -> String {
  let snapshot = Race.done(race);
  return match snapshot.state {
    Race.Short => "short",
    Race.Long => "long",
  };
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Race.run();
  let race = Race.start(Duration.seconds(1i));
  Console.print(finish(race));
  return ExitCode.Success;
}
```

## 13.9 Leaving a state

Status: Approved.

[machines.leave.cancel] **Approved.** Leaving a state cancels its unfinished work and timers. A result that comes later is dropped.

[machines.leave.reenter] **Approved.** A target that names the current state leaves it and enters it again ([machines.target.reenter]). Its work and timers are cancelled and started again. `stay` keeps them ([machines.stay.keeps]).

```tero
// Valid
on OrderEvent.Pay => stay;
```

```tero
// Valid
on OrderEvent.Pay => Paying { attempt };
```

*Note:* in state `Paying`, the first line keeps the running charge. The second line cancels it and starts a new charge.

## 13.10 Contextual keywords and names

Status: Approved.

See [names.keyword.contextual], [names.keyword.contextual_inside] and [names.scope.state_name].

```tero
// Valid
fn is_paid(snapshot: Snapshot<OrderWorkflow>) -> Bool {
  return snapshot.state == OrderWorkflow.Paid;
}
```

```tero
// Invalid: [names.keyword.contextual_inside]
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    let context = TimerContext { limit };
    return context;
  }

  start state Idle {
    on TimerEvent.Begin | TimerEvent.Halt => stay;
  }
}
```

```tero
// Invalid: [names.scope.state_name]
fn is_paid(snapshot: Snapshot<OrderWorkflow>) -> Bool {
  return snapshot.state == Paid;
}
```

## 13.11 The machine capability

Status: Open.

```
MachineRun = type_name "." "run" "(" ")" .
```

Chapter 11 uses `MachineRun` in `with` (11.6).

[machines.capability.name] **Approved.** A machine's name is three things: the capability (`needs OrderWorkflow`), the type of its states (`OrderWorkflow.Paying { attempt }`) and the namespace of its operations (`OrderWorkflow.start(...)`).

[machines.capability.needs] **Approved.** Talking to a machine is a capability. A function that calls a machine's operations lists the machine in its `needs` line. There's no separate line for machines.

[machines.capability.run] **Approved.** `with OrderWorkflow.run();` provides the capability. Every machine started through it belongs to that region. The machine ends when the region ends.

[machines.capability.run_forms] **Draft.** `run()` can be put in place with either `with` form of chapter 11. Forced by: `run()` provides a capability, and the `with` forms are how code provides one.

[machines.capability.run_needs] **Draft.** Where `with OrderWorkflow.run()` is written, a handler must be in place for every capability in the machine's `needs` line. The enclosing function lists those it doesn't provide. Forced by: work uses the handlers in place in the `run()` region ([machines.work.handlers]), and a function needs what the code it runs needs (chapter 11).

[machines.capability.region_end] **Draft.** When the region ends, the unfinished work and timers of its machines are cancelled. Forced by: the machines end with the region ([machines.capability.run]), and work never outlives the region that started it (chapter 14).

See [memory.machine.region].

[machines.capability.fake] **Approved.** Because talking to a machine is a capability, a test can provide it with a fake handler instead of `run()`.

[machines.capability.fake_form] **Open.** How is a handler for a machine's capability written, and what operation signatures does it implement?

[machines.capability.other_region] **Provisional.** An address works through any `run()` region of its machine type while the machine is running. Once the region that started the machine has ended, the machine has ended: `send`, `wait` and `snapshot` fail with `MachineEnded` ([machines.ops.ended]). `done` can't fail ([machines.done.no_fail]), so on a machine that ended because its region ended, without reaching a final state, it stops the program with a defect that cites this rule. This holds even for a machine that had reached a final state: the region of a machine is freed when the region that started it ends ([memory.machine.free]), so its final snapshot is gone.

```tero
// Valid
needs Clock, Payments
fn checkout(order_id: OrderId) -> String {
  with OrderWorkflow.run();
  let order = place_order(order_id);
  return outcome(order);
}
```

```tero
// Invalid: [machines.capability.run_needs]
fn checkout(order_id: OrderId) -> String {
  with OrderWorkflow.run();
  let order = place_order(order_id);
  return outcome(order);
}
```

```tero
// Valid
// main prints "ended idle"
from "@tero/host" import { Clock, Console, native_clock, native_console };

type TimerEvent =
  | Begin
  | Halt;

type TimerContext = {
  limit: Duration,
};

needs Clock
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    return TimerContext { limit };
  }

  start state Idle {
    on TimerEvent.Begin => Running;
    on TimerEvent.Halt => stay;
  }

  state Running {
    after context.limit => Idle;
    on TimerEvent.Begin => stay;
    on TimerEvent.Halt => Idle;
  }
}

fn state_name(snapshot: Snapshot<Timer>) -> String {
  return match snapshot.state {
    Timer.Idle => "idle",
    Timer.Running => "running",
  };
}

fn describe(result: Result<Snapshot<Timer>, MachineEnded>) -> String {
  return match result {
    Result.Ok { value } => state_name(value),
    Result.Err { error: MachineEnded.Ended } => "ended",
  };
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Timer.run();
  let old = with Timer.run() {
    return Timer.start(Duration.seconds(5i));
  };
  let live = Timer.start(Duration.seconds(5i));
  let first = describe(catch Timer.snapshot(old));
  let second = describe(catch Timer.snapshot(live));
  Console.print("{first} {second}");
  return ExitCode.Success;
}
```

## 13.12 start, send, wait, snapshot and done

Status: Draft.

[machines.start] **Approved.** `OrderWorkflow.start(arguments)` starts a machine and returns an `Address<OrderWorkflow>`. The arguments are the machine's parameters, in order. `start` can't fail.

[machines.send] **Approved.** `OrderWorkflow.send(address, event)` queues an event and returns Unit at once.

[machines.wait_event] **Approved.** `OrderWorkflow.wait(address, event)` sends the event and waits until the machine has handled it. It returns a snapshot of the state and the context after the transition.

[machines.wait_event.rejection] **Approved.** When the event is rejected, `wait` fails with the rejection. A function that calls `wait` lists the rejection type in its `fails` line, unless it handles it.

[machines.wait_event.never] **Draft.** When the rejection type is Never, `wait` fails only with `MachineEnded`. Forced by: Never has no values, so no rejection exists.

[machines.snapshot.call] **Approved.** `OrderWorkflow.snapshot(address)` waits until the machine has handled every event queued before the call. It then returns a snapshot of the current state and context. It sends no event, changes nothing and can't be rejected. A machine needs no event that only reads its state.

[machines.ops.ended] **Approved.** `send`, `wait` and `snapshot` fail with `MachineEnded` when the machine has ended. A call to any of them is a call that can fail (chapter 12). `send` and `snapshot` fail with nothing else.

[machines.ops.final_queued] **Provisional.** When a machine reaches a final state, the events still in its queue are dropped. A pending `wait(address, event)` for one of them fails with `MachineEnded`. A `send` after that fails with `MachineEnded` ([machines.ops.ended]).

[machines.done] **Approved.** `OrderWorkflow.done(address)` waits until the machine reaches a final state. It returns a snapshot whose state can only be a final state. A `match` on that state covers the final states only.

[machines.done.final_required] **Approved.** `done` on a machine with no final state is a compile error.

[machines.done.no_fail] **Approved.** `done` can't fail.

[machines.done.type] **Provisional.** The snapshot that `done` returns has the type `FinalSnapshot<M>`. It has the fields `state` and `context`, as `Snapshot<M>` has, but its `state` can only be one of M's final states. `FinalSnapshot<M>` is a distinct type from `Snapshot<M>`: neither converts to the other, and a function that wants one doesn't accept the other.

[machines.done.already_ended] **Provisional.** When the machine is already in a final state, `done` returns the final snapshot at once, every time it is called, for as long as the region of the machine's `run()` lasts. A machine that ended because its region ended can't be reached by `done`, except through [machines.capability.other_region], which is still open.

```tero
// Valid
needs OrderWorkflow
fn place_order(order_id: OrderId) -> Address<OrderWorkflow> {
  return OrderWorkflow.start(order_id, Duration.seconds(5i));
}

needs OrderWorkflow
fails MachineEnded, OrderRejection
fn cancel(order: Address<OrderWorkflow>) -> Snapshot<OrderWorkflow> {
  return try OrderWorkflow.wait(order, OrderEvent.Cancel);
}

needs OrderWorkflow
fn outcome(order: Address<OrderWorkflow>) -> String {
  let ended = OrderWorkflow.done(order);
  return match ended.state {
    OrderWorkflow.Delivered => "delivered",
    OrderWorkflow.Cancelled => "cancelled",
  };
}

needs Outbox
fails MachineEnded
fn confirm_later(outbox: Address<Outbox>, email: Email) -> Unit {
  try Outbox.send(outbox, OutboxEvent.Queue { email });
}

needs OrderWorkflow
fails MachineEnded
fn is_paid_now(order: Address<OrderWorkflow>) -> Bool {
  let current = try OrderWorkflow.snapshot(order);
  return current.state == OrderWorkflow.Paid;
}
```

```tero
// Invalid: [machines.wait_event.rejection]
needs OrderWorkflow
fails MachineEnded
fn cancel(order: Address<OrderWorkflow>) -> Snapshot<OrderWorkflow> {
  return try OrderWorkflow.wait(order, OrderEvent.Cancel);
}
```

```tero
// Invalid: [machines.ops.ended]
needs Outbox
fn confirm_later(outbox: Address<Outbox>, email: Email) -> Unit {
  Outbox.send(outbox, OutboxEvent.Queue { email });
}
```

```tero
// Invalid: [machines.done.final_required]
needs Outbox
fn drained(outbox: Address<Outbox>) -> Snapshot<Outbox> {
  return Outbox.done(outbox);
}
```

```tero
// Invalid: [machines.capability.needs]
fn place_order(order_id: OrderId) -> Address<OrderWorkflow> {
  return OrderWorkflow.start(order_id, Duration.seconds(5i));
}
```

```tero
// Valid
// main prints "short short"
from "@tero/host" import { Clock, Console, native_clock, native_console };

type RaceEvent =
  | Go;

type RaceContext = {
  delay: Duration,
};

needs Clock
machine Race(delay: Duration) -> Machine<RaceContext, RaceEvent, Never> {
  initial {
    return RaceContext { delay };
  }

  start state Racing {
    after context.delay => Short;
    on RaceEvent.Go => stay;
  }

  final state Short;
}

needs Race
fn finish(race: Address<Race>) -> String {
  let snapshot = Race.done(race);
  return match snapshot.state {
    Race.Short => "short",
  };
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Race.run();
  let race = Race.start(Duration.seconds(1i));
  let first = finish(race);
  let second = finish(race);
  Console.print("{first} {second}");
  return ExitCode.Success;
}
```

```tero
// Valid
// main prints "short"
from "@tero/host" import { Clock, Console, native_clock, native_console };

type RaceEvent =
  | Go;

type RaceContext = {
  delay: Duration,
};

needs Clock
machine Race(delay: Duration) -> Machine<RaceContext, RaceEvent, Never> {
  initial {
    return RaceContext { delay };
  }

  start state Racing {
    after context.delay => Short;
    on RaceEvent.Go => Long;
  }

  final state Short;
  final state Long;
}

fn describe(end: FinalSnapshot<Race>) -> String {
  return match end.state {
    Race.Short => "short",
    Race.Long => "long",
  };
}

needs Race
fn finish(race: Address<Race>) -> String {
  return describe(Race.done(race));
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Race.run();
  let race = Race.start(Duration.milliseconds(20i));
  Console.print(finish(race));
  return ExitCode.Success;
}
```

```tero
// Invalid: [machines.done.type]
type RaceEvent =
  | Go;

machine Race() -> Machine<Unit, RaceEvent, Never> {
  start state Racing {
    on RaceEvent.Go => Over;
  }

  final state Over;
}

fn plain(snapshot: Snapshot<Race>) -> String {
  let _ = snapshot;
  return "snapshot";
}

needs Race
fn finish(race: Address<Race>) -> String {
  return plain(Race.done(race));
}
```

## 13.13 Address and Snapshot

Status: Provisional.

[machines.address.value] **Approved.** `Address<M>` is the type of a running machine's address. It's an ordinary immutable value. It can be stored, passed, captured, held by a handler and sent in an event. Every copy refers to the same machine.

[machines.address.equality] **Provisional.** Addresses can't be compared. `==` or `!=` on an `Address<M>`, or on any type that holds an address at any depth, is a compile error, as for function values ([expressions.comparison.function_fields]). An address can't be a map key or a set item. *Note:* a program compares what machines hold by comparing their snapshots, which are values: `try Timer.snapshot(first) == try Timer.snapshot(second)` is written as two bindings, as in the example below. See [expressions.comparison.functions].

[machines.snapshot.form] **Approved.** A snapshot is `Snapshot { state, context }`: the machine's state and context when the operation that gives it returns. For `wait`, that is after the event; for `snapshot`, after the events queued before the call; for `done`, in a final state. In `Snapshot<M>`, `state` has the type of M's states and `context` has M's context type.

[machines.snapshot.copy] **Approved.** A snapshot is copied out of the machine. Later transitions don't change it.

```tero
// Valid
needs OrderWorkflow
fails MachineEnded, OrderRejection
fn retry_delay_after_pay(order: Address<OrderWorkflow>) -> Duration {
  let snapshot = try OrderWorkflow.wait(order, OrderEvent.Pay);
  return snapshot.context.retry_delay;
}
```

```tero
// Valid
// main prints "true"
from "@tero/host" import { Clock, Console, native_clock, native_console };

type TimerEvent =
  | Begin
  | Halt;

type TimerContext = {
  limit: Duration,
};

needs Clock
machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    return TimerContext { limit };
  }

  start state Idle {
    on TimerEvent.Begin => Running;
    on TimerEvent.Halt => stay;
  }

  state Running {
    after context.limit => Idle;
    on TimerEvent.Begin => stay;
    on TimerEvent.Halt => Idle;
  }
}

needs Timer
fails MachineEnded
fn same_state(first: Address<Timer>, second: Address<Timer>) -> Bool {
  let before = try Timer.snapshot(first);
  let after = try Timer.snapshot(second);
  return before == after;
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  with Timer.run();
  let first = Timer.start(Duration.seconds(1i));
  let second = Timer.start(Duration.seconds(1i));
  let same = catch same_state(first, second);
  let shown = match same {
    Result.Ok { value } => "{value}",
    Result.Err { error: MachineEnded.Ended } => "ended",
  };
  Console.print(shown);
  return ExitCode.Success;
}
```

```tero
// Invalid: [machines.address.equality]
type PingEvent =
  | Ping;

machine Pinger() -> Machine<Unit, PingEvent, Never> {
  start state Waiting {
    on PingEvent.Ping => stay;
  }
}

fn same_machine(first: Address<Pinger>, second: Address<Pinger>) -> Bool {
  return first == second;
}
```

## 13.14 Ending and MachineEnded

Status: Approved.

[machines.end.when] **Approved.** A machine ends when it reaches a final state, or when the region of its `run()` ends.

See [failures.builtin.types].

```tero
// Valid
needs Outbox
fn queue_or_skip(outbox: Address<Outbox>, email: Email) -> Bool {
  let queued = catch Outbox.send(outbox, OutboxEvent.Queue { email });
  return match queued {
    Result.Ok { ... } => true,
    Result.Err { error: MachineEnded.Ended } => false,
  };
}
```

## 13.15 Background work

Status: Approved.

[machines.background] **Approved.** Work that outlives the call that started it lives in a machine. A function hands the work over by sending an event. Its signature shows the machine in `needs`. No other form lets work outlive its call (chapter 14).

```tero
// Valid
needs Outbox
fails MachineEnded
fn confirm_later(outbox: Address<Outbox>, email: Email) -> Unit {
  try Outbox.send(outbox, OutboxEvent.Queue { email });
}
```