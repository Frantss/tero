mod support;

use support::*;

#[test]
fn records_sums_and_brands_lower_to_values() {
    let program = lowered(&format!(
        "{HOST}
type InvoiceId = brand String;

type Invoice = {{
  id: InvoiceId,
  amount: Int,
  paid: Bool,
}};

type Stage =
  | NotDue
  | Late {{ days: Int }};

fn mark_paid(invoice: Invoice) -> Invoice {{
  return Invoice {{ ...invoice, paid: true }};
}}

fn describe(invoice: Invoice) -> String {{
  return \"{{invoice.id}} owes {{invoice.amount}}\";
}}

fn main() -> ExitCode {{
  with native_console();
  let invoice = Invoice {{ id: InvoiceId {{ value: \"inv_1\" }}, amount: 40i, paid: false }};
  let stage = Stage.Late {{ days: 3i }};
  let none = Stage.NotDue;
  let paid = mark_paid(invoice);
  let maybe = Option.Some {{ value: paid.amount }};
  Console.print(describe(paid));
  return ExitCode.Success;
}}
"
    ));
    snapshot("records_sums_and_brands", &program);
    let invoice = program
        .types
        .iter()
        .find(|t| t.name == "Invoice")
        .expect("a record");
    assert!(matches!(invoice.kind, tero_core::TypeKind::Record { .. }));
    let brand = program
        .types
        .iter()
        .position(|t| t.name == "InvoiceId")
        .expect("a brand has a type of its own");
    let (_, inner) = program
        .brands
        .iter()
        .find(|(id, _)| id.0 as usize == brand)
        .expect("the brand is listed");
    assert!(matches!(
        program.types[inner.0 as usize].kind,
        tero_core::TypeKind::String
    ));
}

#[test]
fn a_generic_function_is_specialised_once_per_type_argument() {
    let program = lowered(
        r#"fn pass<T>(value: T) -> T {
  return value;
}

fn main() -> ExitCode {
  let a = pass(1i);
  let b = pass(2i);
  let c = pass("text");
  let d = pass(Option.Some { value: 3i });
  return ExitCode.Success;
}
"#,
    );
    snapshot("generic_instances", &program);
    let names: Vec<&str> = program.functions.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["main", "pass<Int>", "pass<String>", "pass<Option<Int>>"]
    );
}

#[test]
fn an_unused_function_is_not_lowered() {
    let program = lowered(
        r#"fn unused(value: Int) -> Int {
  return value;
}

fn main() -> ExitCode {
  return ExitCode.Success;
}
"#,
    );
    assert_eq!(program.functions.len(), 1);
}

#[test]
fn a_constant_needs_the_value_the_checker_evaluated() {
    let mut fixture = fixture(
        r#"let limit = 40i;

fn main() -> ExitCode {
  return ExitCode.Failure { code: limit };
}
"#,
    );
    assert_eq!(fixture.typed.constants.len(), 1);
    assert!(fixture.lower().is_ok());
    fixture.typed.constants.clear();
    let error = fixture.lower().expect_err("no constant value");
    assert!(error.message.contains("constant limit has no value"));
}

#[test]
fn equality_on_a_type_holding_an_array_is_an_ordinary_comparison() {
    let program = lowered(
        r#"type Box = {
  items: Array<Int>,
};

fn same(a: Box, b: Box) -> Bool {
  return a == b;
}

fn main() -> ExitCode {
  let one = Box { items: [1i, 2i] };
  let equal = same(one, one);
  return ExitCode.Success;
}
"#,
    );
    snapshot("collection_equality", &program);
    assert!(
        program.undecided.is_empty(),
        "[expressions.comparison.collections]"
    );
}

#[test]
fn an_int_intrinsic_keeps_its_catalogued_defects() {
    let program = lowered(
        r#"fn main() -> ExitCode {
  let magnitude = Int.abs(-4i);
  return ExitCode.Failure { code: magnitude };
}
"#,
    );
    let text = tero_core::print_program(&program);
    assert!(
        text.contains("call intrinsic IntAbs(-4i) -> Int defects [prelude.int.defects]"),
        "{text}"
    );
}

#[test]
fn collection_literals_lower_to_values_and_consuming_forms() {
    let program = lowered(
        r#"fn grow(items: Array<Int>, last: Int) -> Array<Int> {
  return [...items, last];
}

fn put_first(items: Array<Int>, first: Int) -> Array<Int> {
  return [first, ...items];
}

fn spread(first: Array<Int>, second: Int) -> Array<Int> {
  return [0i, ...first, second];
}

fn main() -> ExitCode {
  let items = [1i, 2i, 3i];
  let more = grow(items, 4i);
  let other = put_first(more, 0i);
  let all = spread(other, 9i);
  let table = #{ "a": 1i, "b": 2i };
  let unique = #[1i, 2i];
  return ExitCode.Success;
}
"#,
    );
    snapshot("collections", &program);
}

#[test]
fn a_pipe_runs_its_steps_in_order_and_its_last_step_is_a_tail_call() {
    let program = lowered(
        r#"fn add(a: Int, b: Int) -> Int {
  return a + b;
}

fn double(a: Int) -> Int {
  return a * 2i;
}

fn chained(n: Int) -> Int {
  return n |> add(%, 1i) |> double(%);
}

fn main() -> ExitCode {
  let result = 5i |> add(%, 1i) |> chained(%);
  return ExitCode.Failure { code: result };
}
"#,
    );
    snapshot("pipe", &program);
    let chained = program
        .functions
        .iter()
        .find(|f| f.name == "chained")
        .unwrap();
    assert!(matches!(chained.body.end, tero_core::BlockEnd::TailCall(_)));
}

#[test]
fn float_and_decimal_arithmetic_have_no_integer_defect_site() {
    let program = lowered(
        r#"fn mix(a: Float, b: Float) -> Float {
  return a * b - a;
}

fn main() -> ExitCode {
  let value = mix(1.5f, 2.0f);
  return ExitCode.Success;
}
"#,
    );
    let text = tero_core::print_program(&program);
    assert!(text.contains("floatmultiply l0, l1!\n"), "{text}");
    assert!(!text.contains("defect memory.defect.overflow"), "{text}");
}

#[test]
fn a_with_block_gives_its_value_and_a_short_circuit_becomes_an_if() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

fn check(a: Bool, b: Bool) -> Bool {
  return a and b;
}

fn main() -> ExitCode {
  let outcome = with native_console() {
    Console.print("inside");
    return check(true, false);
  };
  let flag = not outcome;
  return ExitCode.Success;
}
"#,
    );
    snapshot("with_block_and_logic", &program);
}

#[test]
fn a_shorthand_field_reads_the_local_of_the_same_name() {
    let program = lowered(
        r#"type Point = {
  x: Int,
  y: Int,
};

fn main() -> ExitCode {
  let x = 1i;
  let y = 2i;
  let point = Point { x, y };
  return ExitCode.Failure { code: point.y };
}
"#,
    );
    let text = tero_core::print_program(&program);
    assert!(text.contains("record Point (1i, 2i)"), "{text}");
}

#[test]
fn ordering_durations_carries_its_defect_site() {
    let fixture = fixture(
        r#"fn shorter(a: Duration, b: Duration) -> Bool {
  return a < b;
}

fn main() -> ExitCode {
  let a = Duration.hours(1i);
  let b = Duration.hours(2i);
  let result = shorter(a, b);
  return ExitCode.Success;
}
"#,
    );
    let program = lower_fixture(&fixture);
    let text = tero_core::print_program(&program);
    assert!(
        text.contains("lt<Duration> l0!, l1! defect expressions.comparison.duration_order"),
        "{text}"
    );
    assert!(text.contains("call intrinsic DurationHours(1i)"), "{text}");
}

#[test]
fn equality_on_collections_lowers_to_the_same_comparison_whether_or_not_an_operand_is_a_constant() {
    let source = r#"
let one = [1i];
let other = [1i];
fn main() -> ExitCode {
    let _ = one == one;
    let _ = one != one;
    let _ = one == other;
    return ExitCode.Success;
}
"#;
    let program = lowered(source);
    assert!(
        program.undecided.is_empty(),
        "[expressions.comparison.collections]"
    );
}
