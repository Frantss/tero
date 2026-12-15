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
