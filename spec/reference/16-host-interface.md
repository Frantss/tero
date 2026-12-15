# 16. Host interface

Status: Open.

The host is the environment that runs a program: an operating system for a native executable, or a WebAssembly runtime. This chapter states what the host provides and how a program reaches it. Most of it isn't decided yet.

## 16.1 What the host provides

Status: Open.

[host.reach.capability] **Approved.** A program reaches everything outside itself through a capability: files, network, database, clock, random numbers, environment, arguments and console. A program has no other form to reach them.

[host.reach.foreign] **Approved.** A program reaches C or JavaScript libraries only through capabilities that the host provides. A program has no form that calls C or JavaScript directly.

[host.target] **Approved.** An implementation must build native executables and WebAssembly modules. An implementation has no JavaScript target.

[host.capability.names] **Provisional.** The host capabilities are `Clock` (this section), `Console`, `Args`, `Env`, `Fs`, `Http`, `Net` and `Random`. Chapter 19 states their operations and failures, including reading a file line by line ([host.fs.lines]). There's no database capability: database drivers are packages written over `Net` ([host.net.purpose]).

[host.capability.module] **Provisional.** The standard module `"@tero/host"` provides the host capabilities and their real handlers ([host.module.contents]). A program imports them from `"@tero/host"`. They aren't in the prelude (chapter 17). *Note:* `@tero` paths name standard modules ([modules.path.standard]).

[host.clock.capability] **Approved.** `Clock` is the host capability for the current time and for waiting. It's Temporal's `Temporal.Now`, with `wait` added:

```tero
effect Clock {
  instant() -> Instant;
  zoned_date_time(zone: TimeZone) -> ZonedDateTime;
  date_time(zone: TimeZone) -> DateTime;
  date(zone: TimeZone) -> Date;
  time(zone: TimeZone) -> Time;
  wait(duration: Duration) -> Unit;
}
```

[host.clock.now] **Approved.** `instant()`, `zoned_date_time(zone)`, `date_time(zone)`, `date(zone)` and `time(zone)` give the current moment, as Temporal's `Temporal.Now.instant()`, `zonedDateTimeISO(zone)`, `plainDateTimeISO(zone)`, `plainDateISO(zone)` and `plainTimeISO(zone)`.

[host.clock.zone] **Approved.** Every `Clock` operation that needs a zone takes one. `Clock` has no default zone and no operation that gives the host's zone. A program that uses one zone in many places provides it through a capability of its own.

[host.clock.wait] **Approved.** `wait(duration)` returns when the duration has passed.

[host.clock.steady] **Approved.** `wait`, machine timers ([machines.after.clock]) and the limit of `Tasks.within` ([tasks.within.clock]) measure steady time. A change to the wall clock, such as the host setting its time, doesn't move them. The other `Clock` operations read the wall clock.

[host.clock.exact_duration] **Draft.** A duration with years, months, weeks or days given to `wait`, to a machine timer or to `Tasks.within` is a defect. Forced by: steady time has no calendar and no zone, so these durations are measured as `Instant.add` measures them ([prelude.instant.add]).

[host.clock.not_positive] **Provisional.** `wait` with a zero or negative duration returns at once, after the other ready tasks have run: it yields, and the waiting task goes to the back of the ready queue. A fake clock ([host.test.fake_clock_form]) does not advance for it. A `Tasks.within` with a zero or negative limit has a limit that has already passed: its function stops at its first capability call with `TimedOut.After`, and a function that makes no capability call returns its value ([tasks.within.late_value]). See [machines.after.not_positive].
[host.wasm] **Provisional.** A WebAssembly host provides `Console`, `Clock` and `Tasks`. A program that installs another host handler, such as `native_fs()` or `native_http()`, is a compile error when it builds for WebAssembly. *Note:* this list is good for now, and the owner may extend it.

*Note:* The reference compiler outputs C and uses clang to build native executables and WebAssembly. This is not normative.

```tero
// Valid
needs Clock
fn days_late(invoice: Invoice, zone: TimeZone) -> Int {
  return Invoice.days_overdue(invoice, Clock.date(zone));
}
```

*Note:* Without the `needs Clock` line, the example is a compile error (chapter 11).

```tero
// Valid
effect BusinessZone {
  current() -> TimeZone;
}

handler fixed_zone(zone: TimeZone) -> BusinessZone {
  current() {
    return zone;
  }
}

needs BusinessZone, Clock
fn days_late(invoice: Invoice) -> Int {
  let today = Clock.date(BusinessZone.current());
  return Invoice.days_overdue(invoice, today);
}

needs Clock
fails TemporalFailure
fn days_late_in_madrid(invoice: Invoice) -> Int {
  let madrid = try TimeZone.from("Europe/Madrid");
  with fixed_zone(madrid);
  return days_late(invoice);
}
```

*Note:* `BusinessZone` is the program's own capability. The functions that need the zone list it, and the code above them puts one handler in place.

```tero
// Valid
needs Clock
fn pause() -> Unit {
  Clock.wait(Duration.seconds(1i));
}
```

```tero
// Invalid: [expressions.call.positional]
needs Clock
fn today() -> Date {
  return Clock.date();
}
```

```tero
// Valid
needs Clock
fn yield_now() -> Unit {
  Clock.wait(Duration.seconds(0i));
}
```

## 16.2 Entry point

Status: Provisional.

```
MainDecl = [ FailsLine ] "fn" "main" "(" ")" "->" "ExitCode" Block .
```

[host.entry.main] **Approved.** The entry point is `fn main() -> ExitCode`. It takes no parameters.

[host.entry.real_handlers] **Approved.** Only entry points get the real handlers from the host: `main` and integration tests ([host.test.integration]). It's a compile error to put a host handler in place anywhere else. Other tests provide fakes.

[host.entry.exit_code] **Provisional.** `main` gives an `ExitCode` ([prelude.exit_code]). For `ExitCode.Success`, the host ends the process with exit status 0. For `ExitCode.Failure { code }`, it ends the process with exit status `code`. A `code` outside 1 to 255 is a defect.

[host.entry.signature] **Approved.** `main` has no `needs` line. It may have a `fails` line. A failure that reaches the end of `main` ends the process with exit status 1, and the host writes the failure value to standard error, in the form test reports use ([host.test.report]).

[host.entry.count] **Provisional.** A program has exactly one `fn main() -> ExitCode`. It may be in any module of the project. No `main`, or more than one, is a compile error.

[host.entry.handler_names] **Approved.** The host's real handlers are standard-library functions named `native_` followed by the capability's name in snake_case: `native_clock()`, `native_tasks()`, `native_random()`, `native_env()`, `native_args()`, `native_console()`, `native_fs()`, `native_http()`, `native_net()`. Only an entry point can put them in place ([host.entry.real_handlers]), with `with` statements or blocks.

[host.entry.args] **Approved.** Command-line arguments are read through the `Args` capability, and environment variables through the `Env` capability. The host provides both handlers.

[host.entry.server] **Approved.** A program serves HTTP with `Http.serve(port, (request) => ...)` in `main`. It runs until the program stops. The function value runs once per request, concurrently with other requests, and gives a Response. It can't fail ([failures.lambda.no_fail]), so it turns every failure into a Response. The host contains each request's defects: a defect stops only that request.

[host.entry.server_main] **Provisional.** It's a compile error to call `Http.serve` anywhere other than in the body of `main`, including a function that `main` calls.

[host.entry.schedule] **Approved.** Tero has no schedule form. Scheduled work is started from outside the program, by a scheduler that runs it once each time.

[host.entry.requests] **Approved.** The function value given to `Http.serve` uses the handlers in place in `main` where it's written ([expressions.function.effects]). `Http.serve` ends only when the program stops, so those handlers outlive every request.

```tero
// Valid
fn main() -> ExitCode {
  return ExitCode.Success;
}
```

```tero
// Valid
type StartFailure =
  | MissingConfig;

fails StartFailure
fn main() -> ExitCode {
  fail StartFailure.MissingConfig;
}
```

```tero
// Invalid: [host.entry.server_main]
from "@tero/host" import { Http, Response, ServeFailure };

needs Http
fails ServeFailure
fn serve_hello(port: Int) -> Unit {
  try Http.serve(port, (_) => Response.text(200i, "hello"));
}
```

```tero
// Invalid: [host.entry.signature]
from "@tero/host" import { Console };

needs Console
fn main() -> ExitCode {
  Console.print("started");
  return ExitCode.Success;
}
```

```tero
// Invalid: [host.entry.main]
fn main() -> Int {
  return 0i;
}
```

## 16.3 Defects at the host boundary

Status: Open.

[host.defect.request] **Approved.** The host's server handler contains defects, one boundary per request. A defect in a request stops only that request. A program has no form for this boundary. A defect anywhere else stops the whole program (chapter 15, defects).

[host.defect.response] **Open.** What the host's server sends to the client of a request that a defect stopped.

[host.run.stalled] **Provisional.** A program that has no ready task, no pending host operation and no timer, while `main` hasn't returned, can never run again: it has stalled. A stalled program is a defect that cites this rule, and it shows the position of the wait that `main` is blocked in, when the implementation knows it.

## 16.4 Tests and fakes

Status: Approved.

Testing is defined in chapter 18.

## 16.5 Data at the boundary

Status: Open.

[host.boundary.validation] **Open.** The form for checking data that comes from outside the program. Until it's decided, boundary code decodes and checks values by hand.

[host.boundary.formats] **Provisional.** HTTP requests and responses are the types `Request` and `Response` of `"@tero/host"`, and a status code is an `Int` (19.5). JSON is decoded and encoded by `"@tero/json"`, which fails with `JsonFailure` (19.9).

## 16.6 Cancellation from outside

Status: Open.

See [tasks.cancel.outside].

[host.cancel.signal] **Open.** How a request from the user or the operating system to stop the program, such as an interrupt, reaches the program.