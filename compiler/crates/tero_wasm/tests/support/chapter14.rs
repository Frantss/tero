use super::{
    sample as clock,
    support::*,
    tasks::{invoke_rooted_examples, native},
};
use tero_base::Roots;
const REFERENCE: &str = include_str!("../../../../../spec/reference/14-concurrency.md");

const FIXTURES: &str = r#"
effect Fixture {}
fn errors(count:Int) -> String { return "errors {count}"; }
handler fixture_tasks() -> Fixture {}

needs Clock, Console
handler prices() -> Suppliers {
    price(product, supplier) {
        Console.print("wait {product.value} {supplier.value}");
        Clock.wait(Duration.milliseconds(1i));
        Console.print("resume");
        return 10.0d;
    }
}

fn success(amount: Decimal) -> Result<Result<Decimal, SupplierFailure>, TimedOut> {
    return Result.Ok { value: Result.Ok { value: amount } };
}

needs Clock, Tasks, Suppliers, Console
fn exercise() -> ExitCode {
    let request = QuoteRequest { product: ProductId { value: "tea" }, supplier: SupplierId { value: "shop" } };
    let fastest = fastest_price(request.product, [request.supplier]);
    let ok = match fastest { Result.Ok { value } => "{value}", Result.Err { error } => errors(Array.length(error)) };
    Console.print("race {ok}");
    let first = quote(request);
    let second = catch price_in_time(request);
    let taxed = catch taxed_price(request);
    let group = quote_all([request]);
    let mapped = quoted_requests([request]);
    let expected = success(10.0d);
    let quoted = first.priced == expected;
    let plain = second == expected;
    let total = taxed == success(12.0d);
    let grouped = Array.get(group, 0i) == Option.Some { value: first };
    let extracted = Array.get(mapped, 0i) == Option.Some { value: request };
    Console.print("checked {quoted} {plain} {total} {grouped} {extracted}");
    return ExitCode.Success;
}

fn main() -> ExitCode {
    with native_console();
    with fixture_clock();
    with prices();
    with fixture_tasks();
    return ExitCode.Success;
}
"#;

#[test]
fn chapter_fourteen_clock_examples() {
    let mut blocks = REFERENCE
        .split("```tero\n")
        .skip(1)
        .map(|fence| fence.split_once("```").unwrap().0);
    let mut source = format!(
        "from \"@tero/host\" import {{ Clock, Console, native_console }};\n{}",
        blocks.next().unwrap()
    );
    for block in blocks {
        if let Some(valid) = block.strip_prefix("// Valid\n")
            && (valid.contains("needs Clock, Tasks, Suppliers")
                || valid.contains("fn fastest_price("))
            && !source.contains(valid)
        {
            source.push_str(valid);
        }
    }
    source.push_str(FIXTURES);
    let bytes = clock::emit_with_clock(&source, Roots::Every, invoke_rooted_examples);
    let (stdout, events) = printed(&run_everywhere("chapter14", &bytes, &Host::FakeClock));
    let mut expected: Vec<_> = (1..=6)
        .map(|ms| format!(r#"{{"event":"wake","nanos":"{ms}000000"}}"#))
        .collect();
    expected.push(exit_line(0));
    assert_eq!(
        events, expected,
        "[tasks.within.clock] [host.test.fake_clock_form]"
    );
    assert_eq!(
        stdout,
        format!(
            "wait tea shop\nresume\nrace 10.0\n{}checked true true true true true\n",
            "wait tea shop\nresume\n".repeat(5)
        ),
        "[tasks.within.caller] [tasks.all.order]"
    );
}

fn tasks(name: &str, helpers: &str, body: &str) -> (String, Vec<String>) {
    let bytes = native(&format!(
        r#"{helpers}
needs Console, Clock, Tasks
fn exercise() -> ExitCode {{
    {body}
    return ExitCode.Success;
}}"#
    ));
    printed(&run_everywhere(name, &bytes, &Host::FakeClock))
}

const RUNS: &str = r#"
effect Guard {}
fn errors(count:Int) -> String { return "errors {count}"; }
needs Clock, Console
handler track(n:Int) -> Guard {
    cleanup {
        Clock.wait(Duration.nanoseconds(1i));
        Console.print("clean {n}");
    }
}
needs Clock, Console
fn work(n:Int) -> String {
    with track(n);
    Console.print("start {n}");
    Clock.wait(Duration.nanoseconds(n));
    Console.print("end {n}");
    return "result {n}";
}
needs Clock, Console
fn attempt(n:Int) -> Result<String, String> {
    let value = work(n);
    return match n {
        1i => Result.Err { error: value },
        _ => Result.Ok { value },
    };
}
"#;

#[test]
fn bounded_runs_copy_results_in_input_order() {
    let (out, events) = tasks(
        "all",
        RUNS,
        r#"
    let items = Tasks.all([9i, 2i, 3i], 2i, (n) => work(n));
    let a = Array.get(items, 0i) == Option.Some { value: "result 9" };
    let b = Array.get(items, 1i) == Option.Some { value: "result 2" };
    let c = Array.get(items, 2i) == Option.Some { value: "result 3" };
    Console.print("{a} {b} {c}");"#,
    );
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[tasks.all.form] {events:?}"
    );
    assert_eq!(
        out,
        "start 9\nstart 2\nend 2\nclean 2\nstart 3\nend 3\nclean 3\nend 9\nclean 9\ntrue true true\n",
        "[tasks.all.order] [tasks.memory.separate]"
    );
}

#[test]
fn first_discards_failures_and_joins_cancelled_cleanup() {
    let (out, events) = tasks(
        "first",
        RUNS,
        r#"
    let value = Tasks.first([20i, 1i, 3i, 4i], 2i, (n) => attempt(n));
    let won = match value { Result.Ok { value: text } => text, Result.Err { error } => errors(Array.length(error)) };
    Console.print("joined {won}");"#,
    );
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[tasks.first.form] {events:?}"
    );
    assert_eq!(
        out,
        "start 20\nstart 1\nend 1\nclean 1\nstart 3\nend 3\nclean 3\nclean 20\njoined result 3\n",
        "[tasks.cancel.stop] [tasks.cancel.cleanup] [tasks.scope.own]"
    );
}

#[test]
fn within_stops_at_a_wait_and_keeps_the_limit() {
    let (out, events) = tasks(
        "timeout",
        RUNS,
        r#"
    let limit = Duration.nanoseconds(5i);
    let value = catch Tasks.within(limit, () => work(90i));
    let timed = match value { Result.Err { error: TimedOut.After { limit: actual } } => actual == limit, Result.Ok { ... } => false };
    Console.print("joined {timed}");"#,
    );
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[tasks.within.form] {events:?}"
    );
    assert_eq!(
        out, "start 90\nclean 90\njoined true\n",
        "[tasks.within.limit_field] [tasks.within.stop_point]"
    );
}

#[test]
fn outer_timeout_cancels_every_child() {
    let (out, events) = tasks(
        "outer",
        RUNS,
        r#"
    let limit = Duration.nanoseconds(5i);
    let value = catch Tasks.within(limit, () => Tasks.all([20i, 30i, 40i], 2i, (n) => work(n)));
    let timed = match value { Result.Err { error: TimedOut.After { limit: actual } } => actual == limit, Result.Ok { ... } => false };
    Console.print("joined {timed}");"#,
    );
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[tasks.cancel.scope] {events:?}"
    );
    assert_eq!(
        out, "start 20\nstart 30\nclean 20\nclean 30\njoined true\n",
        "[tasks.cancel.scope] [tasks.scope.no_outlive]"
    );
}

#[test]
fn first_with_one_error_returns_the_error_array() {
    let (out, events) = tasks(
        "single-error",
        RUNS,
        r#"
    let result = Tasks.first([1i], 1i, (n) => attempt(n));
    let failed = match result {
        Result.Err { error } => Array.get(error, 0i) == Option.Some { value: "result 1" },
        Result.Ok { ... } => false,
    };
    Console.print("{failed}");"#,
    );
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[tasks.first.all_fail] {events:?}"
    );
    assert_eq!(
        out, "start 1\nend 1\nclean 1\ntrue\n",
        "[tasks.first.all_fail]"
    );
}

#[test]
fn empty_all_and_direct_callbacks() {
    let (out, events) = tasks(
        "direct",
        r#"
needs Tasks
fn more(items:Array<Int>) -> Array<Int> {
    return Tasks.all(items, 3i, (n) => n + 1i);
}
"#,
        r#"
    let empty = Array.length(more([]));
    let values = more([0i,1i,2i,3i,4i]);
    let last = Array.get(values,4i) == Option.Some { value: 5i };
    let immediate = catch Tasks.within(Duration.hours(1i), () => 17i);
    let ok = immediate == Result.Ok { value: 17i };
    Console.print("{empty} {last} {ok}");"#,
    );
    assert_eq!(events, [exit_line(0)], "[tasks.within.caller]");
    assert_eq!(out, "0 true true\n", "[tasks.all.form] [tasks.all.order]");
}

#[test]
fn first_stops_on_open_inputs_and_nonpositive_limits() {
    for (name, items, limit, rule) in [
        ("empty", "[]", 1, "tasks.first.empty"),
        ("errors", "[1i,1i]", 2, "tasks.first.error_order"),
        ("limit", "[2i]", 0, "tasks.limit.below_one"),
    ] {
        let (_, events) = tasks(
            name,
            RUNS,
            &format!(
                r#"
    let _ = Tasks.first({items}, {limit}i, (n) => attempt(n));"#
            ),
        );
        let stop = events.last().unwrap();
        let kind = if limit == 0 { "defect" } else { "undecided" };
        assert!(
            stop.contains(&format!(r#""kind":"{kind}","{kind}":"#)),
            "[{rule}] {stop}"
        );
        assert!(
            stop.contains(rule) && stop.contains("app/main.tero"),
            "[{rule}] {events:?}"
        );
    }
}

#[test]
fn nested_deadlines_cancel_only_the_expiring_scope() {
    let helpers = format!(
        r#"{RUNS}
needs Tasks, Clock, Console
fn inner() -> Bool {{
    let limit=Duration.nanoseconds(3i);
    let result=catch Tasks.within(limit, () => work(50i));
    return result == Result.Err {{ error: TimedOut.After {{ limit }} }};
}}
"#
    );
    let (out, events) = tasks(
        "nested",
        &helpers,
        r#"
    let result = catch Tasks.within(Duration.nanoseconds(20i), () => inner());
    let ok = result == Result.Ok { value: true };
    Console.print("{ok}");"#,
    );
    assert_eq!(
        events.last(),
        Some(&exit_line(0)),
        "[tasks.within.form] {events:?}"
    );
    assert_eq!(out, "start 50\nclean 50\ntrue\n", "[tasks.cancel.scope]");
}

#[test]
fn within_uses_the_installed_clock_and_joins_its_wait() {
    let source = r#"
needs Console
handler immediate() -> Clock {
    instant() { return @1970-01-01T00:00Z; }
    zoned_date_time(zone) { return Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone); }
    date_time(zone) { return ZonedDateTime.to_date_time(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }
    date(zone) { return ZonedDateTime.to_date(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }
    time(zone) { return ZonedDateTime.to_time(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }
    wait(duration) { Console.print("clock {duration}"); }
}

needs Console, Tasks
fn local() -> Bool {
    with immediate();
    let limit = Duration.seconds(9i);
    let value = catch Tasks.within(limit, () => Tasks.all([1i], 1i, (n) => n));
    return match value {
        Result.Err { error: TimedOut.After { limit: actual } } => actual == limit,
        Result.Ok { ... } => false,
    };
}"#;
    let (out, events) = tasks(
        "installed-clock",
        source,
        r#"
    let stopped = local();
    Clock.wait(Duration.nanoseconds(1i));
    Console.print("{stopped}");"#,
    );
    assert_eq!(
        events,
        [r#"{"event":"wake","nanos":"1"}"#.to_string(), exit_line(0)],
        "[tasks.within.clock]"
    );
    assert_eq!(out, "clock PT9S\ntrue\n", "[tasks.within.clock]");
}

#[test]
fn cancellation_during_cleanup_preserves_the_wait_and_joins_it() {
    let helpers = r#"
effect Guard {}
needs Clock, Console
handler watch(n:Int) -> Guard {
    cleanup {
        Console.print("closing {n}");
        Clock.wait(Duration.nanoseconds(n));
        Console.print("closed {n}");
    }
}
needs Clock, Console
fn race(n:Int) -> Result<Int,String> {
    with watch(n);
    return Result.Ok { value:n };
}
"#;
    let (out, events) = tasks(
        "shield",
        helpers,
        r#"
    let _ = Tasks.first([10i, 2i], 2i, (n) => race(n));
    Console.print("joined");"#,
    );
    assert_eq!(
        events,
        [
            r#"{"event":"wake","nanos":"2"}"#.to_string(),
            r#"{"event":"wake","nanos":"10"}"#.to_string(),
            exit_line(0)
        ],
        "[tasks.cancel.cleanup]"
    );
    assert_eq!(
        out, "closing 10\nclosing 2\nclosed 2\nclosed 10\njoined\n",
        "[tasks.scope.own]"
    );
}

#[test]
fn cancelled_wait_never_resumes_across_its_old_deadline() {
    let (out, events) = tasks(
        "stale-wait",
        RUNS,
        r#"
    let _ = catch Tasks.within(Duration.nanoseconds(2i), () => work(10i));
    Console.print("returned");
    Clock.wait(Duration.nanoseconds(20i));
    Console.print("past");"#,
    );
    assert_eq!(
        events,
        [
            r#"{"event":"wake","nanos":"2"}"#.to_string(),
            r#"{"event":"wake","nanos":"3"}"#.to_string(),
            r#"{"event":"wake","nanos":"23"}"#.to_string(),
            exit_line(0)
        ],
        "[tasks.cancel.scope]"
    );
    assert_eq!(
        out, "start 10\nclean 10\nreturned\npast\n",
        "[tasks.cancel.cleanup]"
    );
}

#[test]
fn ten_thousand_cancelled_waits_reuse_timer_and_stack_storage() {
    let bytes = native(
        r#"
needs Clock, Console
fn wait_long() -> Int {
    Clock.wait(Duration.hours(1i));
    Console.print("stale");
    return 1i;
}
needs Tasks, Clock, Console
fn repeat(left:Int) -> ExitCode {
    let _ = catch Tasks.within(Duration.nanoseconds(1i), () => wait_long());
    return match left { 1i => ExitCode.Success, _ => repeat(left - 1i) };
}
needs Tasks, Clock, Console
fn exercise() -> ExitCode {
    return repeat(10_000i);
}"#,
    );
    let events = run_everywhere("cancel-cycles", &bytes, &Host::Limited(64));
    assert_eq!(
        events,
        [
            r#"{"cycles":10000,"peakTimers":2,"remaining":0}"#.to_string(),
            exit_line(0)
        ],
        "[tasks.within.form] [memory.scope.extent]"
    );
}
