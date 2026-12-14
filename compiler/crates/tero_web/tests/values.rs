mod support;

use support::*;

fn run_source(name: &str, main: &str) -> Run {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    run_everywhere(name, &compile_valid(&project))
}

fn assert_prints(name: &str, main: &str, lines: &[&str]) {
    let run = run_source(name, main);
    let expected: String = lines.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(run.stdout, expected, "{name}");
    assert_eq!(run.stderr, "", "{name}");
    assert_eq!(run.end, exit_line(0), "{name}");
}

const SHAPES: &str = r#"from "@tero/host" import { Console, native_console };

type Shape =
  | Circle { radius: Int }
  | Rect { width: Int, height: Int }
  | Empty;

type Wrapped =
  | Boxed { inner: Shape }
  | Plain;

fn Shape.describe(shape: Shape) -> String {
  return match shape {
    Shape.Circle { radius } => "circle {radius}",
    Shape.Rect { width, height } => "rect {width} by {height}",
    Shape.Empty => "empty",
  };
}

fn describe(wrapped: Wrapped) -> String {
  return match wrapped {
    Wrapped.Boxed { inner: Shape.Circle { radius } } => "boxed circle {radius}",
    Wrapped.Boxed { inner: Shape.Rect { ... } as rect } => Shape.describe(rect),
    Wrapped.Boxed { inner: Shape.Empty } => "boxed empty",
    Wrapped.Plain => "plain",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(describe(Wrapped.Boxed { inner: Shape.Circle { radius: 3i } }));
  Console.print(describe(Wrapped.Boxed { inner: Shape.Rect { width: 4i, height: 5i } }));
  Console.print(describe(Wrapped.Boxed { inner: Shape.Empty }));
  Console.print(describe(Wrapped.Plain));
  return ExitCode.Success;
}
"#;

#[test]
fn a_match_over_nested_variants_picks_the_right_arm() {
    assert_prints(
        "shapes",
        SHAPES,
        &["boxed circle 3", "rect 4 by 5", "boxed empty", "plain"],
    );
}

const RECORDS: &str = r#"from "@tero/host" import { Console, native_console };

type Place = { city: String, zip: Int };
type Customer = { name: String, address: Place, active: Bool };

fn move_to(customer: Customer, city: String) -> Customer {
  let address = Place { ...customer.address, city };
  return Customer { ...customer, address };
}

fn deactivate(customer: Customer) -> Customer {
  return Customer { ...customer, active: false };
}

fn main() -> ExitCode {
  with native_console();
  let ana = Customer { name: "Ana", address: Place { city: "Lima", zip: 15_001i }, active: true };
  let moved = move_to(ana, "Quito");
  let idle = deactivate(moved);
  Console.print("{ana.name} {ana.address.city} {ana.address.zip} {ana.active}");
  Console.print("{moved.name} {moved.address.city} {moved.address.zip} {moved.active}");
  Console.print("{idle.name} {idle.address.city} {idle.active}");
  return ExitCode.Success;
}
"#;

#[test]
fn records_with_spread_keep_the_other_fields_and_nest() {
    assert_prints(
        "records",
        RECORDS,
        &[
            "Ana Lima 15001 true",
            "Ana Quito 15001 true",
            "Ana Quito false",
        ],
    );
}

const OPTIONS: &str = r#"from "@tero/host" import { Console, native_console };

fn parse_flag(text: String) -> Option<Bool> {
  return match text {
    "yes" => Option.Some { value: true },
    "no" => Option.Some { value: false },
    _ => Option.None,
  };
}

fn flag_text(flag: Option<Bool>) -> String {
  return match flag {
    Option.Some { value: true } => "on",
    Option.Some { value: false } => "off",
    Option.None => "unknown",
  };
}

fn checked(amount: Int) -> Result<Int, String> {
  return match amount {
    ..=-1i => Result.Err { error: "negative" },
    _ => Result.Ok { value: amount },
  };
}

fn report(result: Result<Int, String>) -> String {
  return match result {
    Result.Ok { value } => "ok {value}",
    Result.Err { error } => "error {error}",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(flag_text(parse_flag("yes")));
  Console.print(flag_text(parse_flag("no")));
  Console.print(flag_text(parse_flag("maybe")));
  Console.print(report(checked(7i)));
  Console.print(report(checked(-2i)));
  return ExitCode.Success;
}
"#;

#[test]
fn option_and_result_flows_match_on_their_variants() {
    assert_prints(
        "options",
        OPTIONS,
        &["on", "off", "unknown", "ok 7", "error negative"],
    );
}

const ARRAYS: &str = r#"from "@tero/host" import { Console, native_console };

type Parts = { first: String, rest: Array<String> };

fn split(names: Array<String>) -> Option<Parts> {
  return match names {
    [] => Option.None,
    [first, ...rest] => Option.Some { value: Parts { first, rest } },
  };
}

fn head(names: Array<String>) -> String {
  return match split(names) {
    Option.Some { value } => value.first,
    Option.None => "-",
  };
}

fn tail(names: Array<String>) -> Array<String> {
  return match names {
    [] => [],
    [_, ...rest] => rest,
  };
}

fn shape(names: Array<String>) -> String {
  return match names {
    [] => "empty",
    [only] => "one {only}",
    [first, second] => "two {first} {second}",
    [first, _, third] => "three {first} {third}",
    [first, ...rest] => rest_text(first, rest),
  };
}

fn rest_text(first: String, rest: Array<String>) -> String {
  let next = head(rest);
  return "{first} then {next}";
}

fn main() -> ExitCode {
  with native_console();
  let names = ["ana", "bo", "cy", "di"];
  Console.print(head(names));
  Console.print(head(tail(names)));
  Console.print(head(tail(tail(tail(tail(names))))));
  Console.print(shape([]));
  Console.print(shape(["a"]));
  Console.print(shape(["a", "b"]));
  Console.print(shape(["a", "b", "c"]));
  Console.print(shape(names));
  return ExitCode.Success;
}
"#;

#[test]
fn arrays_are_read_by_item_and_sliced_without_copying() {
    assert_prints(
        "arrays",
        ARRAYS,
        &[
            "ana",
            "bo",
            "-",
            "empty",
            "one a",
            "two a b",
            "three a c",
            "ana then bo",
        ],
    );
}

const STRINGS: &str = r#"from "@tero/host" import { Console, native_console };

fn action(command: String) -> String {
  return match command {
    "start" => "starting",
    "stop" => "stopping",
    _ => "unknown {command}",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(action("start"));
  Console.print(action("stop"));
  Console.print(action("jump"));
  Console.print(action(""));
  return ExitCode.Success;
}
"#;

#[test]
fn a_match_on_text_tests_each_literal_in_order() {
    assert_prints(
        "strings",
        STRINGS,
        &["starting", "stopping", "unknown jump", "unknown "],
    );
}

const EQUALITY: &str = r#"from "@tero/host" import { Console, native_console };

type Point = { x: Int, y: Int };
type Mode = | Off | On { level: Int } | Label { text: String };

fn same_point(first: Point, second: Point) -> String {
  return match first == second {
    true => "same",
    false => "different",
  };
}

fn same_mode(first: Mode, second: Mode) -> String {
  return match first == second {
    true => "same",
    false => "different",
  };
}

fn ordered(first: String, second: String) -> String {
  return match first < second {
    true => "before",
    false => match first == second {
      true => "equal",
      false => "after",
    },
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(same_point(Point { x: 1i, y: 2i }, Point { x: 1i, y: 2i }));
  Console.print(same_point(Point { x: 1i, y: 2i }, Point { x: 1i, y: 3i }));
  Console.print(same_mode(Mode.Off, Mode.Off));
  Console.print(same_mode(Mode.Off, Mode.On { level: 1i }));
  Console.print(same_mode(Mode.On { level: 2i }, Mode.On { level: 2i }));
  Console.print(same_mode(Mode.On { level: 2i }, Mode.On { level: 3i }));
  Console.print(same_mode(Mode.Label { text: "a" }, Mode.Label { text: "a" }));
  Console.print(same_mode(Mode.Label { text: "a" }, Mode.Label { text: "b" }));
  Console.print(ordered("apple", "banana"));
  Console.print(ordered("pear", "pear"));
  Console.print(ordered("pear", "peach"));
  Console.print(ordered("pea", "pear"));
  Console.print(ordered("pear", "pea"));
  return ExitCode.Success;
}
"#;

#[test]
fn structural_equality_and_string_order_compare_values() {
    assert_prints(
        "equality",
        EQUALITY,
        &[
            "same",
            "different",
            "same",
            "different",
            "same",
            "different",
            "same",
            "different",
            "before",
            "equal",
            "after",
            "before",
            "after",
        ],
    );
}

const STAGES: &str = r#"from "@tero/host" import { Console, native_console };

type Stage =
  | NotDue
  | Gentle
  | Firm
  | Final { days: Int };

fn Stage.for_days(days: Int) -> Stage {
  return match days {
    ..=0i => Stage.NotDue,
    1i..=13i => Stage.Gentle,
    14i..=29i => Stage.Firm,
    30i.. => Stage.Final { days },
  };
}

fn Stage.label(stage: Stage) -> String {
  return match stage {
    Stage.NotDue => "not due",
    Stage.Gentle | Stage.Firm => "reminded",
    Stage.Final { days } => "final after {days} days",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(Stage.label(Stage.for_days(0i)));
  Console.print(Stage.label(Stage.for_days(5i)));
  Console.print(Stage.label(Stage.for_days(20i)));
  Console.print(Stage.label(Stage.for_days(45i)));
  return ExitCode.Success;
}
"#;

#[test]
fn integer_ranges_choose_the_variant_and_a_variant_carries_its_field() {
    assert_prints(
        "stages",
        STAGES,
        &["not due", "reminded", "reminded", "final after 45 days"],
    );
}

const COLLECTIONS: &str = r#"from "@tero/host" import { Console, native_console };

fn same(first: Array<Int>, second: Array<Int>) -> Bool {
  return first == second;
}

fn main() -> ExitCode {
  with native_console();
  Console.print("before");
  let flag = same([1i, 2i], [1i, 2i]);
  Console.print("{flag}");
  return ExitCode.Success;
}
"#;

#[test]
fn comparing_arrays_stops_with_the_open_rule_at_the_comparison() {
    let run = run_source("collections", COLLECTIONS);
    assert_eq!(run.stdout, "before\n");
    assert_eq!(
        run.end,
        r#"{"event":"undecided","end":{"kind":"undecided","undecided":{"rule":"expressions.comparison.collections","site":{"path":"app/main.tero","line":4,"column":10}}}}"#
    );
}

const CHAIN: &str = r#"from "@tero/host" import { Console, native_console };

type Chain =
  | Link { label: String, next: Chain }
  | End;

fn last_label(chain: Chain, previous: String) -> String {
  return match chain {
    Chain.Link { label, next } => last_label(next, label),
    Chain.End => previous,
  };
}

fn main() -> ExitCode {
  with native_console();
  let chain = Chain.Link {
    label: "a",
    next: Chain.Link { label: "b", next: Chain.Link { label: "c", next: Chain.End } },
  };
  Console.print(last_label(chain, "none"));
  Console.print(last_label(Chain.End, "none"));
  return ExitCode.Success;
}
"#;

#[test]
fn a_self_tail_call_inside_a_match_walks_a_recursive_variant() {
    assert_prints("chain", CHAIN, &["c", "none"]);
}

const UNIT: &str = r#"from "@tero/host" import { Console, native_console };

type Level = | Low | High;
type Task = { name: String, level: Level, done: Bool };

fn check(ok: Bool) -> Result<Unit, String> {
  return match ok {
    true => Result.Ok { value: () },
    false => Result.Err { error: "refused" },
  };
}

fn show(result: Result<Unit, String>) -> String {
  return match result {
    Result.Ok { ... } => "accepted",
    Result.Err { error } => error,
  };
}

fn urgency(task: Task) -> String {
  return match task.level {
    Level.Low => "later {task.name}",
    Level.High => "now {task.name}",
  };
}

fn finish(task: Task) -> Task {
  return Task { ...task, done: true, level: Level.Low };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(show(check(true)));
  Console.print(show(check(false)));
  let task = Task { name: "pay", level: Level.High, done: false };
  Console.print(urgency(task));
  let finished = finish(task);
  Console.print(urgency(finished));
  Console.print("{finished.done} {task.done}");
  return ExitCode.Success;
}
"#;

#[test]
fn fields_without_storage_and_tags_in_records_are_read_and_rebuilt() {
    assert_prints(
        "unit",
        UNIT,
        &["accepted", "refused", "now pay", "later pay", "true false"],
    );
}
