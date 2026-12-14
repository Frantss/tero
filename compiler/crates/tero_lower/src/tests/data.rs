use super::*;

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
    assert!(program.types.iter().all(|t| t.name != "InvoiceId"));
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
fn a_constant_becomes_a_core_constant_operand() {
    let program = lowered(
        r#"let limit = 40i;

fn main() -> ExitCode {
  return ExitCode.Failure { code: limit };
}
"#,
    );
    snapshot("constants", &program);
    assert_eq!(program.constants.len(), 1);
}

#[test]
fn equality_on_a_type_holding_an_array_is_undecided() {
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
    snapshot("undecided_equality", &program);
    assert_eq!(program.undecided.len(), 1);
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
