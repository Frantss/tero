mod support;

use std::cmp::Ordering;

use support::*;

fn run_source(name: &str, main: &str) -> Run {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    run_everywhere(name, &compile_valid(&project))
}

fn assert_runs(name: &str, main: &str, stdout: &[&str], stderr: &[&str], exit: i32) {
    let run = run_source(name, main);
    let lines =
        |lines: &[&str]| -> String { lines.iter().map(|line| format!("{line}\n")).collect() };
    assert_eq!(run.stdout, lines(stdout), "{name} stdout");
    assert_eq!(run.stderr, lines(stderr), "{name} stderr");
    assert_eq!(run.end, exit_line(exit), "{name}");
}

fn six(order: Ordering) -> String {
    let flags = [
        order == Ordering::Equal,
        order != Ordering::Equal,
        order == Ordering::Less,
        order != Ordering::Greater,
        order == Ordering::Greater,
        order != Ordering::Less,
    ];
    flags
        .iter()
        .map(|flag| flag.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

fn six_function(name: &str, ty: &str) -> String {
    format!(
        "fn six_{name}(first: {ty}, second: {ty}) -> String {{
  let same = first == second;
  let different = first != second;
  let less = first < second;
  let at_most = first <= second;
  let greater = first > second;
  let at_least = first >= second;
  return \"{{same}} {{different}} {{less}} {{at_most}} {{greater}} {{at_least}}\";
}}

"
    )
}

fn comparisons() -> String {
    let functions: String = [
        ("dates", "Date"),
        ("times", "Time"),
        ("date_times", "DateTime"),
        ("instants", "Instant"),
        ("texts", "String"),
        ("codes", "Code"),
        ("stamps", "Stamp"),
    ]
    .iter()
    .map(|(name, ty)| six_function(name, ty))
    .collect();
    format!("{COMPARISON_HEAD}{functions}{COMPARISON_MAIN}")
}

const COMPARISON_HEAD: &str = r#"from "@tero/host" import { Console, native_console };

type Code = brand String;
type Stamp = brand Int;

"#;

const COMPARISON_MAIN: &str = r#"fn main() -> ExitCode {
  with native_console();
  Console.print(six_dates(@2026-12-14, @2026-12-14));
  Console.print(six_dates(@2026-12-14, @2026-12-15));
  Console.print(six_dates(@2027-01-01, @2026-12-31));
  Console.print(six_dates(@2026-02-01, @2026-11-01));
  Console.print(six_times(@09:00, @09:00:00.000000001));
  Console.print(six_times(@10:00, @09:59:59.999999999));
  Console.print(six_times(@09:00:30, @09:00:30));
  Console.print(six_date_times(@2026-12-14T09:00, @2026-12-14T09:00:01));
  Console.print(six_date_times(@2026-12-15T00:00, @2026-12-14T23:59:59));
  Console.print(six_date_times(@2026-12-14T09:00, @2026-12-14T09:00));
  Console.print(six_instants(@1969-12-31T23:59:59.5Z, @1970-01-01T00:00:00Z));
  Console.print(six_instants(@1970-01-01T00:00:00.000000001Z, @1970-01-01T00:00:00Z));
  Console.print(six_instants(@2026-12-14T08:00:00Z, @2026-12-14T09:00:00+01:00));
  Console.print(six_texts("apple", "apricot"));
  Console.print(six_texts("ab", "abc"));
  Console.print(six_texts("", "a"));
  Console.print(six_texts("é", "z"));
  Console.print(six_texts("same", "same"));
  Console.print(six_codes(Code { value: "a" }, Code { value: "b" }));
  Console.print(six_stamps(Stamp { value: 9i }, Stamp { value: 3i }));
  Console.print(six_stamps(Stamp { value: 9i }, Stamp { value: 9i }));
  return ExitCode.Success;
}
"#;

#[test]
fn time_values_strings_and_brands_over_them_are_equal_and_ordered() {
    let expected = [
        six(Ordering::Equal),
        six(Ordering::Less),
        six(Ordering::Greater),
        six(Ordering::Less),
        six(Ordering::Less),
        six(Ordering::Greater),
        six(Ordering::Equal),
        six(Ordering::Less),
        six(Ordering::Greater),
        six(Ordering::Equal),
        six(Ordering::Less),
        six(Ordering::Greater),
        six(Ordering::Equal),
        six(Ordering::Less),
        six(Ordering::Less),
        six(Ordering::Less),
        six(Ordering::Greater),
        six(Ordering::Equal),
        six(Ordering::Less),
        six(Ordering::Greater),
        six(Ordering::Equal),
    ];
    let lines: Vec<&str> = expected.iter().map(String::as_str).collect();
    assert_runs("time-comparisons", &comparisons(), &lines, &[], 0);
}

const TEXT: &str = r#"from "@tero/host" import { Console, native_console };

fn show(day: Date, opens: Time, meeting: DateTime, sent: Instant) -> String {
  return "{day}|{opens}|{meeting}|{sent}";
}

fn main() -> ExitCode {
  with native_console();
  Console.print(show(@2026-12-14, @09:00:30.5, @2026-12-14T09:00, @2026-12-14T09:00:00+01:00));
  Console.print(show(@0001-01-01, @00:00, @1999-12-31T23:59:59.123456789, @1969-12-31T23:59:59.5Z));
  let today = @2026-12-14;
  let opening = @09:00;
  Console.print("{today} at {opening}");
  return ExitCode.Success;
}
"#;

#[test]
fn literals_of_the_four_literal_time_types_print_in_the_text_of_temporal() {
    assert_runs(
        "time-text",
        TEXT,
        &[
            "2026-12-14|09:00:30.5|2026-12-14T09:00:00|2026-12-14T08:00:00Z",
            "0001-01-01|00:00:00|1999-12-31T23:59:59.123456789|1969-12-31T23:59:59.5Z",
            "2026-12-14 at 09:00:00",
        ],
        &[],
        0,
    );
}

const SHAPES: &str = r#"from "@tero/host" import { Console, native_console };

type Booking = { name: String, day: Date, at: Time };
type Stay =
  | Open { start: Date }
  | Closed { start: Date, until: DateTime }
  | Never;

fn booking(name: String, day: Date) -> Booking {
  return Booking { name, day, at: @09:00 };
}

fn later(first: Booking, second: Booking) -> Booking {
  return match first.day < second.day {
    true => second,
    false => first,
  };
}

fn describe(stay: Stay) -> String {
  return match stay {
    Stay.Open { start } => "open {start}",
    Stay.Closed { start, until } => "closed {start} {until}",
    Stay.Never => "never",
  };
}

fn limit_check(limit: Date) -> (Date) => Bool {
  return (day) => day <= limit;
}

fn first_day(days: Array<Date>) -> String {
  return match days {
    [first, ...rest] => {
      let more = Array.length(rest);
      return "{first} and {more} more";
    },
    [] => "no days",
  };
}

fn instants_around(moment: Instant) -> Array<Instant> {
  return [moment, @2000-01-01T00:00:00Z];
}

fn lookup(rows: Map<Date, String>, day: Date) -> String {
  return match Map.get(rows, day) {
    Option.Some { value } => value,
    Option.None => "none",
  };
}

fn member(days: Set<Instant>, moment: Instant) -> Bool {
  return Set.contains(days, moment);
}

fn main() -> ExitCode {
  with native_console();
  let ana = booking("Ana", @2026-12-14);
  let bo = booking("Bo", @2026-12-20);
  let chosen = later(ana, bo);
  Console.print("{chosen.name} {chosen.day} {chosen.at}");
  Console.print(describe(Stay.Open { start: @2026-01-02 }));
  Console.print(describe(Stay.Closed { start: @2026-01-02, until: @2026-01-09T18:30 }));
  Console.print(describe(Stay.Never));
  let before = limit_check(@2026-12-31);
  let on_time = before(@2026-12-31);
  let too_late = before(@2027-01-01);
  Console.print("{on_time} {too_late}");
  Console.print(first_day([@2026-03-04, @2026-03-05]));
  Console.print(first_day([]));
  let moments = instants_around(@2026-12-14T08:00:00Z);
  let count = Array.length(moments);
  Console.print("{count}");
  let rows = #{ @2026-12-14: "due", @2026-12-15: "next" };
  Console.print(lookup(rows, @2026-12-15));
  Console.print(lookup(rows, @2026-12-16));
  let seen = #[@2026-12-14T08:00:00Z, @2026-12-14T09:00:00Z];
  let present = member(seen, @2026-12-14T09:00:00+01:00);
  let absent = member(seen, @2026-12-14T10:00:00Z);
  Console.print("{present} {absent}");
  return ExitCode.Success;
}
"#;

#[test]
fn time_values_live_in_records_variants_closures_arrays_maps_and_sets() {
    assert_runs(
        "time-shapes",
        SHAPES,
        &[
            "Bo 2026-12-20 09:00:00",
            "open 2026-01-02",
            "closed 2026-01-02 2026-01-09T18:30:00",
            "never",
            "true false",
            "2026-03-04 and 1 more",
            "no days",
            "2",
            "next",
            "none",
            "true false",
        ],
        &[],
        0,
    );
}

const FAILING: &str = r#"type Late = | Overdue { due: Date, since: Instant };

fails Late
fn main() -> ExitCode {
  fail Late.Overdue { due: @2026-12-14, since: @2026-12-15T08:00:00Z };
}
"#;

#[test]
fn a_failure_that_holds_time_values_is_reported_in_tero_literal_syntax() {
    assert_runs(
        "time-failure",
        FAILING,
        &[],
        &["Late.Overdue { due: @2026-12-14, since: @2026-12-15T08:00:00Z }"],
        1,
    );
}

const STATE: &str = r#"from "@tero/host" import { Console, native_console };

effect Calendar {
  today() -> Date;
}

needs Console
handler fixed_calendar(day: Date) -> Calendar {
  let opening = day;

  today() {
    return opening;
  }

  cleanup {
    Console.print("closing {opening}");
  }
}

needs Calendar
fn greeting() -> String {
  let day = Calendar.today();
  return "today is {day}";
}

fn main() -> ExitCode {
  with native_console();
  with fixed_calendar(@2026-12-14);
  Console.print(greeting());
  return ExitCode.Success;
}
"#;

#[test]
fn a_handler_keeps_a_time_value_in_its_state() {
    assert_runs(
        "time-handler",
        STATE,
        &["today is 2026-12-14", "closing 2026-12-14"],
        &[],
        0,
    );
}

#[test]
fn duration_calendar_and_instant_arithmetic() {
    assert_runs(
        "[prelude.time.temporal]",
        r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
    with native_console();
    let hours = Duration.hours(2i);
    let delta = Duration.subtract(hours, Duration.minutes(15i));
    let day = Date.add(@2028-01-31, Duration.months(1i));
    let moment = Instant.add(Instant.from_epoch_milliseconds(-1i), Duration.nanoseconds(1i));
    let span = Instant.until(moment, Instant.add(moment, hours));
    let stamp = Date.to_date_time(day, @23:30);
    let next = DateTime.add(stamp, delta);
    let time = Time.add(@23:30, hours);
    let ym = Date.to_year_month(day);
    let md = Date.to_month_day(day);
    let clamped = MonthDay.to_date(md, 2_027i);
    let week = Date.until(day, Date.add(day, Duration.weeks(1i)));
    Console.print("{hours} {delta} {day} {moment} {span}");
    Console.print("{next} {time} {ym} {md} {clamped} {week}");
    return ExitCode.Success;
}
"#,
        &[
            "PT2H PT1H45M 2028-02-29 1969-12-31T23:59:59.999000001Z PT7200S",
            "2028-03-01T01:15:00 01:30:00 2028-02 02-29 2027-02-28 P7D",
        ],
        &[],
        0,
    );
}

#[test]
fn parsed_times_preserve_offsets_and_precise_durations() {
    assert_runs(
        "[prelude.zoned.from]",
        r#"from "@tero/host" import { Console, native_console };

fails TemporalFailure
fn main() -> ExitCode {
    with native_console();
    let zone = try TimeZone.from("+05:30");
    let zoned = try ZonedDateTime.from("2024-02-29T23:30Z[UTC]");
    let local = ZonedDateTime.with_time_zone(zoned, zone);
    let duration = try Duration.from("PT1.000000001S");
    let instant = try Instant.from("1969-12-31T23:59:59.999Z");
    let date = try Date.from("2024-02-29");
    let time = try Time.from("00:01:02");
    let stamp = try DateTime.from("2024-02-29T00:01:02");
    let ym = try YearMonth.from("2024-02");
    let md = try MonthDay.from("02-29");
    Console.print("{zoned} {local} {duration} {instant}");
    Console.print("{date} {time} {stamp} {ym} {md}");
    return ExitCode.Success;
}
"#,
        &[
            "2024-02-29T23:30:00+00:00[UTC] 2024-03-01T05:00:00+05:30[+05:30] PT1.000000001S 1969-12-31T23:59:59.999Z",
            "2024-02-29 00:01:02 2024-02-29T00:01:02 2024-02 02-29",
        ],
        &[],
        0,
    );
}

#[test]
fn invalid_text_follows_the_failure_route() {
    assert_runs(
        "[failures.builtin.temporal]",
        r#"fails TemporalFailure
fn main() -> ExitCode {
    let _ = try Date.from("2023-02-29");
    return ExitCode.Success;
}
"#,
        &[],
        &["TemporalFailure.InvalidText { text: \"2023-02-29\" }"],
        1,
    );
}

#[test]
fn duration_limits_and_exact_time_defect_at_the_call() {
    for (i, expr) in [
        "Instant.add(Instant.from_epoch_milliseconds(0i), Duration.days(1i))",
        "Duration.years(4_294_967_296i)",
        "Duration.hours(9_223_372_036_854_775_807i)",
        "Instant.from_epoch_milliseconds(8_640_000_000_000_001i)",
        "Duration.add(Duration.months(1i), Duration.days(1i))",
    ]
    .iter()
    .enumerate()
    {
        let run = run_source(
            &format!("time-defect-{i}"),
            &format!(
                "fn main() -> ExitCode {{\n  let _ = {expr};\n  return ExitCode.Success;\n}}\n"
            ),
        );
        assert!(run.end.contains(r#""rule":"prelude.time.defect","site":{"path":"app/main.tero","line":2,"column":11}"#),"{expr}: {}",run.end);
    }
}

#[test]
fn until_since_and_constrained_calendar_conversions() {
    assert_runs(
        "[prelude.year_month.operations]",
        r#"from "@tero/host" import { Console, native_console };

fails TemporalFailure
fn main() -> ExitCode {
    with native_console();
    let zone = try TimeZone.from("-03:30");
    let first = Date.to_zoned_date_time(@2024-03-01, zone, @00:15);
    let prior = ZonedDateTime.subtract(first, Duration.minutes(20i));
    let midnight = ZonedDateTime.start_of_day(prior);
    let elapsed = ZonedDateTime.since(first, midnight);
    let date = ZonedDateTime.to_date(midnight);
    let ym = Date.to_year_month(date);
    let next = YearMonth.add(ym, Duration.months(14i));
    let span = YearMonth.until(ym, next);
    let order = Duration.compare(Duration.days(1i), Duration.hours(24i));
    let same = order == Ordering.Equal;
    Console.print("{prior} {midnight} {elapsed} {span} {same}");
    return ExitCode.Success;
}
"#,
        &[
            "2024-02-29T23:55:00-03:30[-03:30] 2024-02-29T00:00:00-03:30[-03:30] PT24H15M P1Y2M true",
        ],
        &[],
        0,
    );
}

const EXTENDED_YEARS: &str = r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let last = @+275760-09-13;
  let before = @-000001-01-01;
  let days = #{ @2026-12-14: "kept", @+010000-01-01: "far" };
  Console.print("{last} {before}");
  let far = match Map.get(days, @+010000-01-01) {
    Option.Some { value } => value,
    Option.None => "none",
  };
  Console.print(far);
  return ExitCode.Success;
}
"#;

#[test]
fn a_year_outside_0000_to_9999_is_a_literal_and_prints_with_a_sign_and_six_digits() {
    assert_runs(
        "extended-years",
        EXTENDED_YEARS,
        &["+275760-09-13 -000001-01-01", "far"],
        &[],
        0,
    );
}
