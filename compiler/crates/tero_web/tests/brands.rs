mod support;

use support::*;

fn run_source(name: &str, main: &str) -> Run {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    run_everywhere(name, &compile_valid(&project))
}

const BRANDS: &str = r#"from "@tero/host" import { Console, native_console };

type Pair = { low: Int, high: Int };

type Choice =
  | Yes
  | No { reason: String };

type Tags = brand Array<String>;
type Span = brand Pair;
type Prices = brand Map<String, Int>;
type Answer = brand Choice;

fn describe(answer: Answer) -> String {
  return match answer.value {
    Choice.Yes => "yes",
    Choice.No { reason } => "no {reason}",
  };
}

fn width(span: Span) -> Int {
  return match span {
    Span { value: Pair { low, high } } => high - low,
  };
}

fn main() -> ExitCode {
  with native_console();
  let tags = Tags { value: ["a", "b"] };
  let same = Tags { value: ["a", "b"] };
  let other = Tags { value: ["a"] };
  let span = Span { value: Pair { low: 1i, high: 4i } };
  let prices = Prices { value: #{ "lamp": 10i, "desk": 40i } };
  let both = [...tags.value, ...other.value, "z"];
  let tag_count = Array.length(tags.value);
  let high = span.value.high;
  let equal = tags == same;
  let unequal = tags == other;
  let total = Array.length(both);
  Console.print("{tag_count} {high}");
  Console.print("{equal} {unequal} {total}");
  let span_width = width(span);
  Console.print("{span_width}");
  Console.print(describe(Answer { value: Choice.Yes }));
  Console.print(describe(Answer { value: Choice.No { reason: "late" } }));
  let known = match Map.get(prices.value, "desk") {
    Option.Some { value } => value,
    Option.None => 0i,
  };
  Console.print("{known}");
  return ExitCode.Success;
}
"#;

#[test]
fn brands_wrap_arrays_records_maps_and_sums_and_match_like_records() {
    let run = run_source("brands", BRANDS);
    assert_eq!(run.stdout, "2 4\ntrue false 4\n3\nyes\nno late\n40\n");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

const REPORTED: &str = r#"type Tags = brand Array<String>;
type Note = brand String;
type Refused =
  | Declined { tags: Tags, note: Note };

fails Refused
fn main() -> ExitCode {
  fail Refused.Declined { tags: Tags { value: ["a", "b"] }, note: Note { value: "late" } };
}
"#;

#[test]
fn a_brand_of_an_array_is_reported_as_its_constructor() {
    let run = run_source("brand-report", REPORTED);
    assert_eq!(
        run.stderr,
        "Refused.Declined { tags: Tags { value: [\"a\", \"b\"] }, note: Note { value: \"late\" } }\n"
    );
}

const ORDERED: &str = r#"from "@tero/host" import { Console, native_console };

type Due = brand Date;
type Length = brand Duration;
type Moment = brand Instant;
type Clock = brand Time;
type Month = brand YearMonth;
type Offset = brand Int;
type Label = brand String;

fn main() -> ExitCode {
  with native_console();
  let early = Due { value: @2026-01-31 };
  let late = Due { value: @2026-12-15 };
  let before = early < late;
  let reflexive = early <= early;
  let after = early > late;
  let not_before = late >= early;
  let reversed = late < early;
  Console.print("{before} {reflexive} {after} {not_before} {reversed}");
  let short = Length { value: Duration.minutes(60i) };
  let long = Length { value: Duration.hours(2i) };
  let same = Length { value: Duration.hours(1i) };
  let shorter = short < long;
  let tied = short <= same;
  let longer = short > same;
  let at_least = long >= short;
  let equal = short == same;
  Console.print("{shorter} {tied} {longer} {at_least} {equal}");
  let first = Moment { value: Instant.from_epoch_milliseconds(-5i) };
  let second = Moment { value: Instant.from_epoch_milliseconds(7i) };
  let moment_before = first < second;
  let moment_after = second <= first;
  Console.print("{moment_before} {moment_after}");
  let dawn = Clock { value: @06:00:00 };
  let dusk = Clock { value: @18:30:00 };
  let clock_before = dawn < dusk;
  let clock_after = dusk <= dawn;
  Console.print("{clock_before} {clock_after}");
  let spring = Month { value: Date.to_year_month(@2026-03-01) };
  let summer = Month { value: Date.to_year_month(@2026-06-01) };
  let month_before = spring < summer;
  let month_after = summer <= spring;
  Console.print("{month_before} {month_after}");
  let below = Offset { value: -3i };
  let above = Offset { value: 2i };
  let offset_before = below < above;
  let offset_after = above <= below;
  Console.print("{offset_before} {offset_after}");
  let apple = Label { value: "apple" };
  let pear = Label { value: "pear" };
  let label_before = apple < pear;
  let label_after = pear <= apple;
  Console.print("{label_before} {label_after}");
  return ExitCode.Success;
}
"#;

#[test]
fn brands_of_ordered_types_compare_with_the_order_of_the_wrapped_type() {
    let run = run_source("brand-order", ORDERED);
    assert_eq!(
        run.stdout,
        "true true false true false\ntrue true false true false\ntrue false\ntrue false\ntrue false\ntrue false\ntrue false\n"
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn ordering_a_branded_duration_with_months_defects_at_the_comparison() {
    let run = run_source(
        "brand-duration-defect",
        r#"type Length = brand Duration;

fn main() -> ExitCode {
  let month = Length { value: Duration.months(1i) };
  let days = Length { value: Duration.days(30i) };
  let _ = month < days;
  return ExitCode.Success;
}
"#,
    );
    assert!(
        run.end.contains(r#""rule":"expressions.comparison.duration_order","site":{"path":"app/main.tero","line":6,"column":11}"#),
        "{}",
        run.end
    );
}

#[test]
fn constants_of_branded_times_fold_their_comparisons() {
    let run = run_source(
        "brand-order-constants",
        r#"from "@tero/host" import { Console, native_console };

type Due = brand Date;
type Length = brand Duration;

let opening = Due { value: @2026-01-31 };
let closing = Due { value: @2026-12-15 };
let open_first = opening < closing;
let short = Length { value: Duration.hours(1i) } >= Length { value: Duration.hours(2i) };

fn main() -> ExitCode {
  with native_console();
  Console.print("{open_first} {short}");
  return ExitCode.Success;
}
"#,
    );
    assert_eq!(run.stdout, "true false\n");
    assert_eq!(run.end, exit_line(0));
}
