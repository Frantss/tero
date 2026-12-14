mod support;

use std::collections::BTreeMap;

use support::*;
use tero_web::{CompileOutput, compile_project};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Operation {
    Release,
    Tail,
    Equal,
    Order,
    Key,
    Show,
    Report,
    Capture,
    Handler,
    Payload,
    Element,
}

const OPERATIONS: [Operation; 11] = [
    Operation::Release,
    Operation::Tail,
    Operation::Equal,
    Operation::Order,
    Operation::Key,
    Operation::Show,
    Operation::Report,
    Operation::Capture,
    Operation::Handler,
    Operation::Payload,
    Operation::Element,
];

struct Shape {
    name: &'static str,
    declarations: &'static str,
    ty: &'static str,
    first: &'static str,
    second: &'static str,
    probe: &'static str,
    first_text: &'static str,
    second_text: &'static str,
    literal: &'static str,
    shown: &'static str,
    distinct: bool,
    constant: bool,
}

const SHAPES: &[Shape] = &[
    Shape {
        name: "Bool",
        declarations: "",
        ty: "Bool",
        first: "true",
        second: "false",
        probe: "  return \"{x}\";",
        first_text: "true",
        second_text: "false",
        literal: "true",
        shown: "true",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Int",
        declarations: "",
        ty: "Int",
        first: "7i",
        second: "9i",
        probe: "  return \"{x}\";",
        first_text: "7",
        second_text: "9",
        literal: "7i",
        shown: "7",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Float",
        declarations: "",
        ty: "Float",
        first: "1.5f",
        second: "2.5f",
        probe: "  return \"{x}\";",
        first_text: "1.5",
        second_text: "2.5",
        literal: "1.5f",
        shown: "1.5",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Decimal",
        declarations: "",
        ty: "Decimal",
        first: "3.25d",
        second: "12.50d",
        probe: "  return \"{x}\";",
        first_text: "3.25",
        second_text: "12.50",
        literal: "3.25d",
        shown: "3.25",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "String",
        declarations: "",
        ty: "String",
        first: "\"ada\"",
        second: "\"bob\"",
        probe: "  return \"{x}\";",
        first_text: "ada",
        second_text: "bob",
        literal: "\"ada\"",
        shown: "ada",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Brand over Int",
        declarations: "type Code = brand Int;",
        ty: "Code",
        first: "Code { value: 7i }",
        second: "Code { value: 9i }",
        probe: "  return \"{x.value}\";",
        first_text: "7",
        second_text: "9",
        literal: "Code { value: 7i }",
        shown: "7",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Brand over String",
        declarations: "type Handle = brand String;",
        ty: "Handle",
        first: "Handle { value: \"ada\" }",
        second: "Handle { value: \"bob\" }",
        probe: "  return \"{x.value}\";",
        first_text: "ada",
        second_text: "bob",
        literal: "Handle { value: \"ada\" }",
        shown: "ada",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Date",
        declarations: "",
        ty: "Date",
        first: "@2026-12-14",
        second: "@2026-12-15",
        probe: "  return \"{x}\";",
        first_text: "2026-12-14",
        second_text: "2026-12-15",
        literal: "@2026-12-14",
        shown: "2026-12-14",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Time",
        declarations: "",
        ty: "Time",
        first: "@09:00:30.5",
        second: "@10:00",
        probe: "  return \"{x}\";",
        first_text: "09:00:30.5",
        second_text: "10:00:00",
        literal: "@09:00:30.5",
        shown: "09:00:30.5",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "DateTime",
        declarations: "",
        ty: "DateTime",
        first: "@2026-12-14T09:00",
        second: "@2026-12-14T10:30",
        probe: "  return \"{x}\";",
        first_text: "2026-12-14T09:00:00",
        second_text: "2026-12-14T10:30:00",
        literal: "@2026-12-14T09:00:00",
        shown: "2026-12-14T09:00:00",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Instant",
        declarations: "",
        ty: "Instant",
        first: "@2026-12-14T08:00:00Z",
        second: "@2026-12-14T09:00:00Z",
        probe: "  return \"{x}\";",
        first_text: "2026-12-14T08:00:00Z",
        second_text: "2026-12-14T09:00:00Z",
        literal: "@2026-12-14T08:00:00Z",
        shown: "2026-12-14T08:00:00Z",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Record",
        declarations: "type Person = { name: String, age: Int };",
        ty: "Person",
        first: "Person { name: \"Ana\", age: 31i }",
        second: "Person { name: \"Bo\", age: 40i }",
        probe: "  return \"{x.name} {x.age}\";",
        first_text: "Ana 31",
        second_text: "Bo 40",
        literal: "Person { name: \"Ana\", age: 31i }",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Record with time values",
        declarations: "type Visit = { who: String, on: Date, at: Instant };",
        ty: "Visit",
        first: "Visit { who: \"Ana\", on: @2026-12-14, at: @2026-12-14T08:00:00Z }",
        second: "Visit { who: \"Bo\", on: @2026-12-15, at: @2026-12-15T08:00:00Z }",
        probe: "  return \"{x.who} {x.on} {x.at}\";",
        first_text: "Ana 2026-12-14 2026-12-14T08:00:00Z",
        second_text: "Bo 2026-12-15 2026-12-15T08:00:00Z",
        literal: "Visit { who: \"Ana\", on: @2026-12-14, at: @2026-12-14T08:00:00Z }",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Sum with fields",
        declarations: "type Figure =\n  | Circle { radius: Int }\n  | Square { side: Int, label: String }\n  | Blank;",
        ty: "Figure",
        first: "Figure.Square { side: 3i, label: \"sq\" }",
        second: "Figure.Circle { radius: 5i }",
        probe: "  return match x {\n    Figure.Circle { radius } => \"circle {radius}\",\n    Figure.Square { side, label } => \"square {side} {label}\",\n    Figure.Blank => \"blank\",\n  };",
        first_text: "square 3 sq",
        second_text: "circle 5",
        literal: "Figure.Square { side: 3i, label: \"sq\" }",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Sum of tags",
        declarations: "type Light =\n  | Red\n  | Green;",
        ty: "Light",
        first: "Light.Red",
        second: "Light.Green",
        probe: "  return match x {\n    Light.Red => \"red\",\n    Light.Green => \"green\",\n  };",
        first_text: "red",
        second_text: "green",
        literal: "Light.Red",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Option",
        declarations: "",
        ty: "Option<Int>",
        first: "Option.Some { value: 3i }",
        second: "Option.None",
        probe: "  return match x {\n    Option.Some { value } => \"some {value}\",\n    Option.None => \"none\",\n  };",
        first_text: "some 3",
        second_text: "none",
        literal: "Option.Some { value: 3i }",
        shown: "",
        distinct: true,
        constant: false,
    },
    Shape {
        name: "Result",
        declarations: "",
        ty: "Result<Int, String>",
        first: "Result.Ok { value: 3i }",
        second: "Result.Err { error: \"no\" }",
        probe: "  return match x {\n    Result.Ok { value } => \"ok {value}\",\n    Result.Err { error } => \"err {error}\",\n  };",
        first_text: "ok 3",
        second_text: "err no",
        literal: "Result.Ok { value: 3i }",
        shown: "",
        distinct: true,
        constant: false,
    },
    Shape {
        name: "Record with Option and Result",
        declarations: "type Slots = { maybe: Option<Int>, outcome: Result<Int, String> };",
        ty: "Slots",
        first: "Slots { maybe: Option.Some { value: 3i }, outcome: Result.Ok { value: 4i } }",
        second: "Slots { maybe: Option.None, outcome: Result.Err { error: \"no\" } }",
        probe: "  let left = match x.maybe {\n    Option.Some { value } => \"some {value}\",\n    Option.None => \"none\",\n  };\n  let right = match x.outcome {\n    Result.Ok { value } => \"ok {value}\",\n    Result.Err { error } => \"err {error}\",\n  };\n  return \"{left} {right}\";",
        first_text: "some 3 ok 4",
        second_text: "none err no",
        literal: "Slots { maybe: Option.Some { value: 3i }, outcome: Result.Ok { value: 4i } }",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Array of Int",
        declarations: "",
        ty: "Array<Int>",
        first: "[1i, 2i]",
        second: "[3i]",
        probe: "  return match x {\n    [head, ...rest] => {\n      let more = Array.length(rest);\n      return \"{head} +{more}\";\n    },\n    [] => \"empty\",\n  };",
        first_text: "1 +1",
        second_text: "3 +0",
        literal: "[1i, 2i]",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Array of Date",
        declarations: "",
        ty: "Array<Date>",
        first: "[@2026-12-14, @2026-12-15]",
        second: "[@2027-01-01]",
        probe: "  return match x {\n    [head, ...rest] => {\n      let more = Array.length(rest);\n      return \"{head} +{more}\";\n    },\n    [] => \"empty\",\n  };",
        first_text: "2026-12-14 +1",
        second_text: "2027-01-01 +0",
        literal: "[@2026-12-14, @2026-12-15]",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Array of String",
        declarations: "",
        ty: "Array<String>",
        first: "[\"a\", \"b\"]",
        second: "[\"c\"]",
        probe: "  return String.join(x, \"+\");",
        first_text: "a+b",
        second_text: "c",
        literal: "[\"a\", \"b\"]",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Map",
        declarations: "",
        ty: "Map<String, Int>",
        first: "#{ \"k\": 1i }",
        second: "#{ \"k\": 2i }",
        probe: "  return match Map.get(x, \"k\") {\n    Option.Some { value } => \"k {value}\",\n    Option.None => \"no k\",\n  };",
        first_text: "k 1",
        second_text: "k 2",
        literal: "#{ \"k\": 1i }",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Set",
        declarations: "",
        ty: "Set<Int>",
        first: "#[1i, 2i]",
        second: "#[3i]",
        probe: "  let size = Set.size(x);\n  return \"set {size}\";",
        first_text: "set 2",
        second_text: "set 1",
        literal: "#[1i, 2i]",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Unit",
        declarations: "",
        ty: "Unit",
        first: "()",
        second: "()",
        probe: "  return match x {\n    () => \"unit\",\n  };",
        first_text: "unit",
        second_text: "unit",
        literal: "()",
        shown: "",
        distinct: false,
        constant: true,
    },
    Shape {
        name: "Duration (constant)",
        declarations: "let one_hour = Duration.hours(1i);\nlet two_hours = Duration.hours(2i);",
        ty: "Duration",
        first: "one_hour",
        second: "two_hours",
        probe: "  return \"{x}\";",
        first_text: "PT1H",
        second_text: "PT2H",
        literal: "",
        shown: "PT1H",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "TimeZone (constant)",
        declarations: "let madrid = TimeZone.from(\"Europe/Madrid\");\nlet lima = TimeZone.from(\"America/Lima\");",
        ty: "TimeZone",
        first: "madrid",
        second: "lima",
        probe: "  return \"{x}\";",
        first_text: "Europe/Madrid",
        second_text: "America/Lima",
        literal: "",
        shown: "Europe/Madrid",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "YearMonth (constant)",
        declarations: "let december = Date.to_year_month(@2026-12-14);\nlet january = Date.to_year_month(@2027-01-01);",
        ty: "YearMonth",
        first: "december",
        second: "january",
        probe: "  return \"{x}\";",
        first_text: "2026-12",
        second_text: "2027-01",
        literal: "",
        shown: "2026-12",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "MonthDay (constant)",
        declarations: "let december_day = Date.to_month_day(@2026-12-14);\nlet march_day = Date.to_month_day(@2026-03-04);",
        ty: "MonthDay",
        first: "december_day",
        second: "march_day",
        probe: "  return \"{x}\";",
        first_text: "12-14",
        second_text: "03-04",
        literal: "",
        shown: "12-14",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "ZonedDateTime (constant)",
        declarations: "let nine = ZonedDateTime.from(\"2026-12-14T09:00:00+01:00[Europe/Madrid]\");\nlet ten = ZonedDateTime.from(\"2026-12-14T10:00:00+01:00[Europe/Madrid]\");",
        ty: "ZonedDateTime",
        first: "nine",
        second: "ten",
        probe: "  return \"{x}\";",
        first_text: "2026-12-14T09:00:00+01:00[Europe/Madrid]",
        second_text: "2026-12-14T10:00:00+01:00[Europe/Madrid]",
        literal: "",
        shown: "2026-12-14T09:00:00+01:00[Europe/Madrid]",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Array of Array",
        declarations: "",
        ty: "Array<Array<Int>>",
        first: "[[1i, 2i], [3i]]",
        second: "[[1i, 2i], [4i]]",
        probe: "  return match x {\n    [head, ...rest] => {\n      let more = Array.length(rest);\n      let size = Array.length(head);\n      return \"{size} +{more}\";\n    },\n    [] => \"empty\",\n  };",
        first_text: "2 +1",
        second_text: "2 +1",
        literal: "[[1i, 2i], [3i]]",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Map of Arrays",
        declarations: "",
        ty: "Map<String, Array<Int>>",
        first: "#{ \"k\": [1i] }",
        second: "#{ \"k\": [2i] }",
        probe: "  return match Map.get(x, \"k\") {\n    Option.Some { value } => {\n      let count = Array.length(value);\n      return \"k {count}\";\n    },\n    Option.None => \"no k\",\n  };",
        first_text: "k 1",
        second_text: "k 1",
        literal: "#{ \"k\": [1i] }",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Set of Arrays",
        declarations: "",
        ty: "Set<Array<Int>>",
        first: "#[[1i], [2i]]",
        second: "#[[1i], [3i]]",
        probe: "  let size = Set.size(x);\n  return \"set {size}\";",
        first_text: "set 2",
        second_text: "set 2",
        literal: "#[[1i], [2i]]",
        shown: "",
        distinct: true,
        constant: true,
    },
    Shape {
        name: "Function value",
        declarations: "",
        ty: "(Int) => Int",
        first: "(n) => n + 1i",
        second: "(n) => n * 2i",
        probe: "  let result = x(10i);\n  return \"{result}\";",
        first_text: "11",
        second_text: "20",
        literal: "",
        shown: "",
        distinct: true,
        constant: false,
    },
];

fn header(shape: &Shape, constants: bool) -> String {
    let values = if constants {
        format!(
            "let first_value = {};\nlet second_value = {};\n\n",
            shape.first, shape.second
        )
    } else {
        String::new()
    };
    format!(
        "from \"@tero/host\" import {{ Console, native_console }};\n\n{}\n\n{values}fn probe(x: {}) -> String {{\n{}\n}}\n\n",
        shape.declarations, shape.ty, shape.probe
    )
}

fn main_printing(body: &str) -> String {
    format!(
        "fn main() -> ExitCode {{\n  with native_console();\n{body}  return ExitCode.Success;\n}}\n"
    )
}

fn program_of(shape: &Shape, operation: Operation, constants: bool) -> String {
    let ty = shape.ty;
    let (a, b) = if constants {
        ("first_value", "second_value")
    } else {
        (shape.first, shape.second)
    };
    let body = match operation {
        Operation::Release => format!(
            "fn build() -> {ty} {{\n  return {a};\n}}\n\n{}",
            main_printing("  Console.print(probe(build()));\n")
        ),
        Operation::Tail => format!(
            "fn hold(count: Int, x: {ty}) -> {ty} {{\n  return match count {{\n    0i => x,\n    _ => hold(count - 1i, x),\n  }};\n}}\n\n{}",
            main_printing(&format!("  Console.print(probe(hold(3i, {a})));\n"))
        ),
        Operation::Equal => format!(
            "fn same(x: {ty}, y: {ty}) -> Bool {{\n  return x == y;\n}}\n\nfn differ(x: {ty}, y: {ty}) -> Bool {{\n  return x != y;\n}}\n\n{}",
            main_printing(&format!(
                "  let one = same({a}, {a});\n  let two = same({a}, {b});\n  let three = differ({a}, {b});\n  Console.print(\"{{one}} {{two}} {{three}}\");\n"
            ))
        ),
        Operation::Order => format!(
            "fn below(x: {ty}, y: {ty}) -> Bool {{\n  return x < y;\n}}\n\n{}",
            main_printing(&format!(
                "  let one = below({a}, {b});\n  let two = below({b}, {a});\n  let three = below({a}, {a});\n  Console.print(\"{{one}} {{two}} {{three}}\");\n"
            ))
        ),
        Operation::Key => format!(
            "fn find(rows: Map<{ty}, Int>, key: {ty}) -> Int {{\n  return match Map.get(rows, key) {{\n    Option.Some {{ value }} => value,\n    Option.None => 0i,\n  }};\n}}\n\nfn has(items: Set<{ty}>, item: {ty}) -> Bool {{\n  return Set.contains(items, item);\n}}\n\n{}",
            main_printing(&format!(
                "  let rows = #{{ {a} : 1i, {b} : 2i }};\n  let items = #[{a}];\n  let first = find(rows, {a});\n  let second = find(rows, {b});\n  let present = has(items, {a});\n  let absent = has(items, {b});\n  Console.print(\"{{first}} {{second}} {{present}} {{absent}}\");\n"
            ))
        ),
        Operation::Show => main_printing(&format!(
            "  let shown = {a};\n  Console.print(\"{{shown}}\");\n"
        )),
        Operation::Report => format!(
            "type Boom = | Raised {{ payload: {ty} }};\n\nfails Boom\nfn main() -> ExitCode {{\n  fail Boom.Raised {{ payload: {a} }};\n}}\n"
        ),
        Operation::Capture => format!(
            "fn later(x: {ty}) -> () => String {{\n  return () => probe(x);\n}}\n\n{}",
            main_printing(&format!(
                "  let read = later({a});\n  Console.print(read());\n"
            ))
        ),
        Operation::Handler => format!(
            "effect Holder {{\n  held() -> String;\n}}\n\nhandler keep(x: {ty}) -> Holder {{\n  let kept = x;\n\n  held() {{\n    return probe(kept);\n  }}\n}}\n\nneeds Holder\nfn read() -> String {{\n  return Holder.held();\n}}\n\nfn main() -> ExitCode {{\n  with native_console();\n  with keep({a});\n  Console.print(read());\n  return ExitCode.Success;\n}}\n"
        ),
        Operation::Payload => format!(
            "type Boom = | Raised {{ payload: {ty} }};\n\nfails Boom\nfn raise(x: {ty}) -> Int {{\n  fail Boom.Raised {{ payload: x }};\n}}\n\nfn describe(x: {ty}) -> String {{\n  let outcome = catch raise(x);\n  return match outcome {{\n    Result.Ok {{ value }} => \"ok {{value}}\",\n    Result.Err {{ error: Boom.Raised {{ payload }} }} => probe(payload),\n  }};\n}}\n\n{}",
            main_printing(&format!("  Console.print(describe({a}));\n"))
        ),
        Operation::Element => format!(
            "fn first_of(items: Array<{ty}>) -> String {{\n  return match items {{\n    [head, ...rest] => {{\n      let more = Array.length(rest);\n      let text = probe(head);\n      return \"{{text}} +{{more}}\";\n    }},\n    [] => \"empty\",\n  }};\n}}\n\nfn lookup(rows: Map<Int, {ty}>, key: Int) -> String {{\n  return match Map.get(rows, key) {{\n    Option.Some {{ value }} => probe(value),\n    Option.None => \"none\",\n  }};\n}}\n\n{}",
            main_printing(&format!(
                "  Console.print(first_of([{a}, {b}]));\n  Console.print(lookup(#{{ 1i: {a}, 2i: {b} }}, 2i));\n"
            ))
        ),
    };
    format!("{}{body}", header(shape, constants))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    Prints(Vec<String>),
    Fails(String),
    Rejected(String),
    Stopped(String),
    NotImplemented(String),
    Broken(String),
}

fn field(json: &str, key: &str) -> Option<String> {
    let start = json.find(&format!("\"{key}\":\""))? + key.len() + 4;
    let rest = &json[start..];
    Some(rest[..rest.find('"')?].to_string())
}

fn outcome_of(name: &str, source: &str) -> Outcome {
    let mut project = program("hello");
    project.insert("app/main.tero", source);
    match compile_project(&project) {
        CompileOutput::Diagnostics(json) => match field(&json, "kind").as_deref() {
            Some("not_implemented") => {
                Outcome::NotImplemented(field(&json, "message").unwrap_or_default())
            }
            Some("rule" | "undecided" | "unsupported") => {
                Outcome::Rejected(field(&json, "rule").unwrap_or_default())
            }
            _ => Outcome::Broken(json),
        },
        CompileOutput::Module(bytes) => {
            let run = run_everywhere(name, &bytes);
            let lines = |text: &str| text.lines().map(str::to_string).collect::<Vec<_>>();
            if run.end == exit_line(0) {
                Outcome::Prints(lines(&run.stdout))
            } else if run.end == exit_line(1) {
                Outcome::Fails(run.stderr.trim_end().to_string())
            } else {
                Outcome::Stopped(run.end_text())
            }
        }
    }
}

fn table(constants: bool) -> BTreeMap<(String, Operation), Outcome> {
    let mut found = BTreeMap::new();
    for shape in SHAPES {
        if constants && !shape.constant {
            continue;
        }
        for operation in OPERATIONS {
            let name = format!(
                "matrix-{}-{operation:?}-{constants}",
                shape.name.replace(' ', "-")
            );
            found.insert(
                (shape.name.to_string(), operation),
                outcome_of(&name, &program_of(shape, operation, constants)),
            );
        }
    }
    found
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Expect {
    Prints(Vec<String>),
    Fails(String),
    Rejected(&'static str),
    NotImplemented(&'static str),
}

fn matches(expect: &Expect, outcome: &Outcome) -> bool {
    match (expect, outcome) {
        (Expect::Prints(want), Outcome::Prints(found)) => want == found,
        (Expect::Fails(want), Outcome::Fails(found)) => want == found,
        (Expect::Rejected(want), Outcome::Rejected(found)) => want == found,
        (Expect::NotImplemented(want), Outcome::NotImplemented(found)) => found.contains(want),
        _ => false,
    }
}

const ORDERED: [&str; 12] = [
    "Duration (constant)",
    "YearMonth (constant)",
    "Int",
    "Float",
    "Decimal",
    "String",
    "Brand over Int",
    "Brand over String",
    "Date",
    "Time",
    "DateTime",
    "Instant",
];

fn printed(text: &str) -> Expect {
    Expect::Prints(vec![text.to_string()])
}

fn expected(shape: &Shape, operation: Operation, constants: bool) -> Expect {
    let name = shape.name;
    if name == "ZonedDateTime (constant)" {
        return Expect::Rejected("prelude.time.from");
    }
    let equal_text = if shape.distinct {
        "true false true"
    } else {
        "true true false"
    };
    match operation {
        Operation::Release | Operation::Tail if name == "Unit" => {
            Expect::Rejected("bindings.block.unit")
        }
        Operation::Release | Operation::Tail | Operation::Capture | Operation::Handler => {
            if name == "Function value" {
                return match operation {
                    Operation::Release => printed(shape.first_text),
                    Operation::Handler => printed(shape.first_text),
                    _ => Expect::Rejected("capabilities.lambda.escape_check"),
                };
            }
            printed(shape.first_text)
        }
        Operation::Payload if name == "Function value" => {
            Expect::Rejected("capabilities.lambda.escape_check")
        }
        Operation::Payload => printed(shape.first_text),
        Operation::Equal => match name {
            "Function value" => Expect::Rejected("expressions.comparison.functions"),
            _ => printed(equal_text),
        },
        Operation::Order if ORDERED.contains(&name) => printed("true false false"),
        Operation::Order => Expect::Rejected("expressions.comparison.ordering"),
        Operation::Key => match name {
            "Function value" => Expect::Rejected("types.map.key"),
            "Unit" if constants => printed("2 2 true true"),
            "Unit" => Expect::Rejected("types.map.duplicate"),
            _ => printed("1 2 true false"),
        },
        Operation::Show => match name {
            "Record" | "Record with time values" | "Record with Option and Result" => {
                Expect::Rejected("lexical.interpolation.printable")
            }
            "Unit" => Expect::Rejected("lexical.interpolation.not_printable"),
            _ if shape.shown.is_empty() => {
                Expect::Rejected("expressions.interpolation.other_types")
            }
            _ => printed(shape.shown),
        },
        Operation::Report if name.ends_with("(constant)") => {
            Expect::NotImplemented("the literal text of Duration, YearMonth")
        }
        Operation::Report if name == "Function value" => {
            Expect::NotImplemented("the literal text of function values")
        }
        Operation::Report => Expect::Fails(format!(
            "Boom.Raised {{ payload: {} }}",
            match name {
                "Brand over Int" => "7i",
                "Brand over String" => "\"ada\"",
                _ => shape.literal,
            }
        )),
        Operation::Element => Expect::Prints(vec![
            format!("{} +1", shape.first_text),
            shape.second_text.to_string(),
        ]),
    }
}

fn check_table(constants: bool) {
    let mut wrong = Vec::new();
    for ((shape_name, operation), outcome) in table(constants) {
        let shape = SHAPES
            .iter()
            .find(|shape| shape.name == shape_name)
            .expect("a shape");
        let want = expected(shape, operation, constants);
        if std::env::var_os("TERO_MATRIX_REPORT").is_some() {
            let mode = if constants { "constant" } else { "literal" };
            eprintln!("MATRIX | {mode} | {shape_name} | {operation:?} | {outcome:?}");
        }
        if !matches(&want, &outcome) {
            wrong.push(format!(
                "{shape_name} / {operation:?}: wanted {want:?}, found {outcome:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore = "slow"]
fn every_type_shape_meets_every_operation_the_emitter_generates() {
    check_table(false);
}

#[test]
#[ignore = "slow"]
fn every_type_shape_meets_every_operation_as_a_constant() {
    check_table(true);
}

#[test]
fn a_failure_union_is_a_value_that_moves_compares_and_matches() {
    let run = run_source("matrix-union", UNION);
    assert_eq!(run.stdout, "ok 5\nsmall -1\nbig 50\ntrue false\n");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

fn run_source(name: &str, source: &str) -> Run {
    let mut project = program("hello");
    project.insert("app/main.tero", source);
    run_everywhere(name, &compile_valid(&project))
}

const UNION: &str = r#"from "@tero/host" import { Console, native_console };

type Low = | TooSmall { value: Int };
type High = | TooBig { value: Int, label: String };

fails Low, High
fn check(value: Int) -> Int {
  return match value {
    ..=0i => fail Low.TooSmall { value },
    1i..=9i => value,
    _ => fail High.TooBig { value, label: "big" },
  };
}

fn wrap(value: Int) -> Result<Int, Low | High> {
  return catch check(value);
}

fn describe(outcome: Result<Int, Low | High>) -> String {
  return match outcome {
    Result.Ok { value } => "ok {value}",
    Result.Err { error: Low.TooSmall { value } } => "small {value}",
    Result.Err { error: High.TooBig { value, label } } => "{label} {value}",
  };
}

fn same(first: Result<Int, Low | High>, second: Result<Int, Low | High>) -> Bool {
  return first == second;
}

fn main() -> ExitCode {
  with native_console();
  Console.print(describe(wrap(5i)));
  Console.print(describe(wrap(-1i)));
  Console.print(describe(wrap(50i)));
  let one = same(wrap(50i), wrap(50i));
  let two = same(wrap(50i), wrap(-1i));
  Console.print("{one} {two}");
  return ExitCode.Success;
}
"#;
