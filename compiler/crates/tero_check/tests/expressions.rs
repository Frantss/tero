mod support;

use support::{accepts, accepts_with_data, rejects, rejects_with_data};

#[test]
fn arithmetic_applies_to_numbers() {
    accepts(
        "fn math(a: Int, b: Float, c: Decimal) -> Decimal {\n  let x = a + a * 2i - 1i;\n  let y = b + b;\n  return c + c - 1.0d;\n}\n",
    );
    rejects(
        "fn bad(flag: Bool) -> Bool {\n  return flag + flag;\n}\n",
        &["expressions.arithmetic.operators"],
    );
    rejects(
        "fn bad(value: Option<Int>) -> Int {\n  return -value;\n}\n",
        &["expressions.arithmetic.operators"],
    );
}

#[test]
fn arithmetic_on_a_type_parameter_is_rejected_at_the_definition() {
    rejects(
        "fn add<T>(first: T, second: T) -> T {\n  return first + second;\n}\n",
        &["expressions.arithmetic.operators"],
    );
}

#[test]
fn both_operands_have_one_type() {
    rejects_with_data(
        "fn raise(invoice: Invoice) -> Decimal {\n  return invoice.amount + 1i;\n}\n",
        &["expressions.arithmetic.same_type"],
    );
    rejects(
        "fn total(count: Int, price: Decimal) -> Decimal {\n  return count * price;\n}\n",
        &["expressions.arithmetic.same_type"],
    );
}

#[test]
fn division_needs_a_non_zero_divisor() {
    accepts(
        "fn average(total: Decimal, count: NonZero<Decimal>) -> Decimal {\n  return total / count;\n}\n",
    );
    accepts("fn half(total: Decimal) -> Decimal {\n  return total / 2.0d;\n}\n");
    accepts(
        "fn average(total: Int, count: Int) -> Option<Int> {\n  return match NonZero.from(count) {\n    Option.Some { value } => Option.Some { value: total / value },\n    Option.None => Option.None,\n  };\n}\n",
    );
    rejects(
        "fn average(total: Decimal, count: Decimal) -> Decimal {\n  return total / count;\n}\n",
        &["expressions.arithmetic.divisor"],
    );
    rejects(
        "fn half(total: Decimal) -> Decimal {\n  return total / 2i;\n}\n",
        &["expressions.arithmetic.divisor"],
    );
}

#[test]
fn brands_add_and_subtract_only() {
    accepts_with_data(
        "fn add(left: Cents, right: Cents) -> Cents {\n  return left + right - left;\n}\n",
    );
    rejects_with_data(
        "fn product(first: Cents, second: Cents) -> Cents {\n  return first * second;\n}\n",
        &["expressions.arithmetic.brand_limits"],
    );
    rejects_with_data(
        "fn share(first: Cents, second: Cents) -> Cents {\n  return first / second;\n}\n",
        &["expressions.arithmetic.brand_limits"],
    );
    rejects_with_data(
        "fn flip(first: Cents) -> Cents {\n  return -first;\n}\n",
        &["expressions.arithmetic.brand_limits"],
    );
    rejects_with_data(
        "fn mixed(first: Cents, second: Invoice) -> Cents {\n  return first + second.amount;\n}\n",
        &["expressions.arithmetic.same_type"],
    );
}

#[test]
fn brand_arithmetic_needs_a_number_inside() {
    rejects(
        "type Flag = brand Bool;\n\nfn both(first: Flag, second: Flag) -> Flag {\n  return first + second;\n}\n",
        &["expressions.arithmetic.brand_inner"],
    );
}

#[test]
fn strings_are_joined_by_interpolation() {
    rejects(
        "fn join(first: String, second: String) -> String {\n  return first + second;\n}\n",
        &["expressions.arithmetic.strings"],
    );
    accepts(
        "fn join(first: String, second: String) -> String {\n  return \"{first}{second}\";\n}\n",
    );
}

#[test]
fn arithmetic_on_non_zero_breaks_the_rule() {
    rejects(
        "fn sum(first: NonZero<Int>, second: NonZero<Int>) -> Int {\n  return first + second;\n}\n",
        &["expressions.arithmetic.nonzero"],
    );
}

#[test]
fn comparison_operands_have_one_type() {
    rejects(
        "fn bad(first: Int, second: Float) -> Bool {\n  return first == second;\n}\n",
        &["expressions.comparison.same_type"],
    );
    accepts("fn same(first: Int, second: Int) -> Bool {\n  return first == second;\n}\n");
}

#[test]
fn equality_applies_to_data() {
    accepts_with_data(
        "fn same(first: Stage, second: Stage) -> Bool {\n  return first == second;\n}\n\nfn has_id(invoice: Invoice, id: InvoiceId) -> Bool {\n  return invoice.id == id;\n}\n\nfn same_price() -> Bool {\n  return 2.5d == 2.50d;\n}\n",
    );
    accepts(
        "fn same(first: Array<Int>, second: Array<Int>) -> Bool {\n  return first == second;\n}\n",
    );
}

#[test]
fn functions_cannot_be_compared() {
    rejects(
        "fn same(check: (Int) => Bool, other: (Int) => Bool) -> Bool {\n  return check == other;\n}\n",
        &["expressions.comparison.functions"],
    );
    rejects(
        "type Rule = { name: String, applies: (Int) => Bool };\n\nfn same(first: Rule, second: Rule) -> Bool {\n  return first == second;\n}\n",
        &["expressions.comparison.function_fields"],
    );
    rejects(
        "fn same(first: Array<(Int) => Bool>, second: Array<(Int) => Bool>) -> Bool {\n  return first == second;\n}\n",
        &["expressions.comparison.function_fields"],
    );
}

#[test]
fn ordering_applies_to_ordered_types() {
    accepts_with_data(
        "fn cheaper(first: Decimal, second: Decimal) -> Bool {\n  return first < second;\n}\n\nfn later(first: Date, second: Date) -> Bool {\n  return first >= second;\n}\n\nfn longer(first: Duration, second: Duration) -> Bool {\n  return first > second;\n}\n\nfn less(first: Cents, second: Cents) -> Bool {\n  return first <= second;\n}\n\nfn before(first: String, second: String) -> Bool {\n  return first < second;\n}\n",
    );
    rejects_with_data(
        "fn earlier(first: Stage, second: Stage) -> Bool {\n  return first < second;\n}\n",
        &["expressions.comparison.ordering"],
    );
    rejects_with_data(
        "fn earlier(first: MonthDay, second: MonthDay) -> Bool {\n  return first < second;\n}\n",
        &["expressions.comparison.ordering"],
    );
    rejects_with_data(
        "fn earlier(first: Cents, second: InvoiceId) -> Bool {\n  return first < second;\n}\n",
        &["expressions.comparison.same_type"],
    );
    rejects(
        "fn earlier<T>(first: T, second: T) -> Bool {\n  return first < second;\n}\n",
        &["expressions.comparison.ordering"],
    );
}

#[test]
fn ordering_applies_to_brands_of_every_ordered_type() {
    for inner in [
        "Int",
        "Float",
        "Decimal",
        "String",
        "Instant",
        "ZonedDateTime",
        "DateTime",
        "Date",
        "Time",
        "YearMonth",
        "Duration",
    ] {
        accepts(&format!(
            "type Marked = brand {inner};\n\nfn earlier(first: Marked, second: Marked) -> Bool {{\n  return first < second or first <= second or first > second or first >= second;\n}}\n"
        ));
    }
}

#[test]
fn ordering_rejects_brands_without_built_in_ordering() {
    for inner in ["MonthDay", "TimeZone", "Bool", "Unit", "Array<Int>"] {
        rejects(
            &format!(
                "type Marked = brand {inner};\n\nfn earlier(first: Marked, second: Marked) -> Bool {{\n  return first < second;\n}}\n"
            ),
            &["expressions.comparison.ordering"],
        );
    }
    rejects(
        "type Day = brand Date;\n\ntype Marked = brand Day;\n\nfn earlier(first: Marked, second: Marked) -> Bool {\n  return first < second;\n}\n",
        &["expressions.comparison.ordering"],
    );
    rejects(
        "type Day = brand Date;\n\ntype Length = brand Duration;\n\nfn earlier(first: Day, second: Length) -> Bool {\n  return first < second;\n}\n",
        &["expressions.comparison.same_type"],
    );
    rejects(
        "type Day = brand Date;\n\nfn earlier(first: Day, second: Date) -> Bool {\n  return first < second;\n}\n",
        &["expressions.comparison.same_type"],
    );
}

#[test]
fn logic_operands_are_bool() {
    accepts("fn both(a: Bool, b: Bool) -> Bool {\n  return not a and b;\n}\n");
    rejects(
        "fn both(a: Bool, b: Int) -> Bool {\n  return a and b;\n}\n",
        &["expressions.logic.bool"],
    );
    rejects(
        "fn flip(a: Int) -> Bool {\n  return not a;\n}\n",
        &["expressions.logic.bool"],
    );
}

#[test]
fn calls_give_one_argument_per_parameter() {
    rejects(
        "fn add(a: Int, b: Int) -> Int {\n  return a + b;\n}\n\nfn call() -> Int {\n  return add(1i);\n}\n",
        &["expressions.call.positional"],
    );
    rejects(
        "fn add(a: Int, b: Int) -> Int {\n  return a + b;\n}\n\nfn call() -> Int {\n  return add(1i, 2i, 3i);\n}\n",
        &["expressions.call.positional"],
    );
    accepts(
        "fn add(a: Int, b: Int) -> Int {\n  return a + b;\n}\n\nfn call() -> Int {\n  return add(1i, 2i);\n}\n",
    );
}

#[test]
fn a_free_function_is_called_by_its_bare_name() {
    rejects(
        "fn remind(count: Int) -> Int {\n  return count;\n}\n\nfn call() -> Int {\n  return Reminder.remind(1i);\n}\n\ntype Reminder = { count: Int };\n",
        &["expressions.call.bare"],
    );
}

#[test]
fn a_namespaced_function_is_called_with_its_namespace() {
    rejects(
        "type Stage = | Gentle;\n\nfn Stage.make(days: Int) -> Stage {\n  return Stage.Gentle;\n}\n\nfn call() -> Stage {\n  return make(1i);\n}\n",
        &["expressions.call.qualified"],
    );
}

#[test]
fn field_reads_name_fields_that_exist() {
    accepts_with_data("fn label(invoice: Invoice) -> String {\n  return invoice.id.value;\n}\n");
    rejects_with_data(
        "fn total(invoice: Invoice) -> Decimal {\n  return invoice.total;\n}\n",
        &["expressions.field.record"],
    );
    rejects_with_data(
        "fn total(stage: Stage) -> Decimal {\n  return stage.sent_on;\n}\n",
        &["expressions.field.sum"],
    );
    rejects(
        "fn total(count: Int) -> Int {\n  return count.value;\n}\n",
        &["expressions.field.record"],
    );
}

#[test]
fn interpolation_prints_primitives_brands_and_time_values() {
    accepts_with_data(
        "fn note(invoice: Invoice, days: Int, rate: Float, fee: Decimal, ok: Bool, name: String) -> String {\n  return \"{invoice.id} {days} {rate} {fee} {ok} {name} {invoice.due_date}\";\n}\n",
    );
}

#[test]
fn interpolation_rejects_other_types() {
    rejects_with_data(
        "fn note(invoice: Invoice) -> String {\n  return \"late: {invoice}\";\n}\n",
        &["lexical.interpolation.printable"],
    );
    rejects_with_data(
        "fn note(stage: Stage) -> String {\n  return \"stage {stage}\";\n}\n",
        &["expressions.interpolation.other_types"],
    );
    rejects(
        "fn note(items: Array<Int>) -> String {\n  return \"items {items}\";\n}\n",
        &["expressions.interpolation.other_types"],
    );
    rejects(
        "fn note(found: Option<Int>) -> String {\n  return \"found {found}\";\n}\n",
        &["expressions.interpolation.other_types"],
    );
    rejects(
        "fn note(check: (Int) => Int) -> String {\n  return \"check {check}\";\n}\n",
        &["expressions.interpolation.other_types"],
    );
    rejects(
        "fn note(nothing: Unit) -> String {\n  return \"nothing {nothing}\";\n}\n",
        &["lexical.interpolation.not_printable"],
    );
    rejects(
        "type Nothing = brand Unit;\n\nfn note(nothing: Nothing) -> String {\n  return \"nothing {nothing}\";\n}\n",
        &["lexical.interpolation.not_printable"],
    );
}

#[test]
fn interpolation_reads_field_paths() {
    rejects_with_data(
        "fn note(invoice: Invoice) -> String {\n  return \"{invoice.nothing}\";\n}\n",
        &["expressions.field.record"],
    );
}

#[test]
fn function_values_take_their_types_from_context() {
    accepts_with_data(
        "fn ids(invoices: Array<Invoice>) -> Array<InvoiceId> {\n  return Array.map(invoices, (invoice) => invoice.id);\n}\n\nfn large(invoices: Array<Invoice>, limit: Decimal) -> Array<Invoice> {\n  return Array.filter(invoices, (invoice) => {\n    let big = invoice.amount > limit;\n    return big;\n  },);\n}\n",
    );
}

#[test]
fn a_function_value_with_nothing_to_infer_from_is_a_compile_error_whatever_follows() {
    rejects(
        "fn make() -> Int {\n  let add = (a, b) => a + b;\n  return 1i;\n}\n",
        &["expressions.function.inference_fails"],
    );
    rejects(
        "fn make() -> Int {\n  let add = (a, b) => a + b;\n  return add(1i, 2i);\n}\n",
        &["expressions.function.inference_fails"],
    );
    accepts(
        "fn make(items: Array<Int>) -> Array<Int> {\n  return Array.map(items, (a) => a + 1i);\n}\n",
    );
    accepts("fn make() -> Int {\n  let bump = (a) => a + 1i;\n  return bump(1i);\n}\n");
}

#[test]
fn function_values_are_called_with_parentheses() {
    accepts("fn apply(check: (Int) => Bool, value: Int) -> Bool {\n  return check(value);\n}\n");
    rejects(
        "fn apply(value: Int) -> Bool {\n  return value(1i);\n}\n",
        &["expressions.call.function_value"],
    );
    rejects(
        "fn apply(check: (Int) => Bool, flag: Bool) -> Bool {\n  return check(flag);\n}\n",
        &["types.subtype.none"],
    );
    rejects(
        "fn apply(check: (Int) => Bool) -> Bool {\n  return check();\n}\n",
        &["expressions.call.positional"],
    );
}

#[test]
fn function_value_arguments_are_checked_after_the_others() {
    accepts(
        "fn pick(items: Array<Int>) -> Array<Int> {\n  return Array.filter(items, (item) => item > 1i);\n}\n",
    );
    rejects(
        "fn pick(items: Array<Int>) -> Array<Int> {\n  return Array.filter(items, (item) => item);\n}\n",
        &["types.subtype.none"],
    );
}

#[test]
fn pipes_pass_the_value_to_the_placeholder() {
    accepts_with_data(
        "fn ids(invoices: Array<Invoice>, today: Date) -> Array<InvoiceId> {\n  return invoices\n    |> Array.filter(%, (invoice) => invoice.due_date < today)\n    |> Array.map(%, (invoice) => invoice.id);\n}\n",
    );
    rejects_with_data(
        "fn ids(invoices: Array<Invoice>) -> Array<Decimal> {\n  return invoices\n    |> Array.filter(%, (invoice) => invoice.disputed)\n    |> Array.map(%, (invoice) => invoice.id);\n}\n",
        &["types.subtype.none"],
    );
}
