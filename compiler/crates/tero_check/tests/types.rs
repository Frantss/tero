mod support;

use support::{accepts, accepts_with_data, check_files, rejects, rejects_with_data};

#[test]
fn nominal_typing_rejects_one_brand_for_another() {
    rejects(
        "type Euros = brand Decimal;\ntype Dollars = brand Decimal;\n\nfn to_dollars(amount: Euros) -> Dollars {\n  return amount;\n}\n",
        &["types.nominal"],
    );
}

#[test]
fn nominal_typing_accepts_an_explicit_rebuild() {
    accepts(
        "type Euros = brand Decimal;\ntype Dollars = brand Decimal;\n\nfn to_dollars(amount: Euros, rate: Decimal) -> Dollars {\n  return Dollars { value: amount.value * rate };\n}\n",
    );
}

#[test]
fn two_records_with_one_body_are_two_types() {
    rejects(
        "type A = { x: Int };\ntype B = { x: Int };\n\nfn convert(a: A) -> B {\n  return a;\n}\n",
        &["types.nominal"],
    );
}

#[test]
fn conversion_between_number_types_is_rejected() {
    rejects(
        "fn widen(count: Int) -> Decimal {\n  return count;\n}\n",
        &["types.conversion.none"],
    );
    accepts("fn same(count: Int) -> Int {\n  return count;\n}\n");
}

#[test]
fn subtyping_does_not_exist() {
    rejects(
        "fn unwrap(value: Option<Int>) -> Int {\n  return value;\n}\n",
        &["types.subtype.none"],
    );
}

#[test]
fn never_fits_every_expected_type() {
    accepts_with_data(
        "fails MailFailure\nfn stop() -> Int {\n  fail MailFailure.Unreachable;\n}\n",
    );
}

#[test]
fn a_literal_of_another_type_is_rejected() {
    rejects(
        "type Limits = { retries: Int, ratio: Float };\n\nfn limits() -> Limits {\n  return Limits { retries: 3i, ratio: 0.5d };\n}\n",
        &["types.literal.type"],
    );
    accepts(
        "type Limits = { retries: Int, ratio: Float, fee: Decimal };\n\nfn limits() -> Limits {\n  return Limits { retries: 3i, ratio: 0.5f, fee: 12_500.75d };\n}\n",
    );
}

#[test]
fn unresolved_types_are_rejected() {
    rejects(
        "type Tag<T> = { name: String };\n\nfn make() -> Int {\n  let tag = Tag { name: \"x\" };\n  return 1i;\n}\n",
        &["types.infer.unresolved"],
    );
}

#[test]
fn a_record_that_holds_itself_is_rejected() {
    rejects(
        "type Folder = { name: String, parent: Folder };\n",
        &["types.decl.recursive"],
    );
    accepts(
        "type Folder = { name: String, parent: Option<Folder> };\ntype Tree = { children: Array<Tree> };\n",
    );
}

#[test]
fn two_records_that_hold_each_other_are_one_fault() {
    rejects(
        "type A = { b: B };\ntype B = { a: A };\n",
        &["types.decl.recursive"],
    );
}

#[test]
fn recursive_sum_types_are_allowed() {
    accepts(
        "type Expression =\n  | Number { value: Int }\n  | Sum { left: Expression, right: Expression };\n",
    );
}

#[test]
fn records_must_be_complete() {
    rejects_with_data(
        "fn open(id: InvoiceId) -> Invoice {\n  return Invoice { id, amount: 1.0d };\n}\n",
        &["types.record.complete"],
    );
}

#[test]
fn record_shorthand_is_required() {
    rejects_with_data(
        "fn open(id: InvoiceId, due_date: Date) -> Invoice {\n  return Invoice { id: id, amount: 1.0d, due_date, disputed: false };\n}\n",
        &["types.record.shorthand"],
    );
    accepts_with_data(
        "fn open(id: InvoiceId, due_date: Date) -> Invoice {\n  return Invoice { id, amount: 1.0d, due_date, disputed: false };\n}\n",
    );
}

#[test]
fn a_field_given_twice_is_rejected() {
    rejects(
        "type P = { x: Int };\n\nfn make() -> P {\n  return P { x: 1i, x: 2i };\n}\n",
        &["types.record.field.duplicate"],
    );
}

#[test]
fn an_unknown_field_in_a_record_value_is_rejected() {
    rejects(
        "type P = { x: Int };\n\nfn make() -> P {\n  return P { x: 1i, y: 2i };\n}\n",
        &["types.record.build"],
    );
}

#[test]
fn a_spread_must_have_the_record_type() {
    rejects_with_data(
        "type Draft = { id: InvoiceId, amount: Decimal };\n\nfn from_draft(draft: Draft, due_date: Date) -> Invoice {\n  return Invoice { due_date, ...draft };\n}\n",
        &["types.record.spread.type"],
    );
    accepts_with_data(
        "fn raise(invoice: Invoice, amount: Decimal) -> Invoice {\n  return Invoice { amount, ...invoice };\n}\n",
    );
}

#[test]
fn variants_are_qualified() {
    rejects_with_data(
        "fn closing(today: Date) -> Stage {\n  return Final { sent_on: today };\n}\n",
        &["types.variant.qualified"],
    );
    accepts_with_data(
        "fn closing(today: Date) -> Stage {\n  return Stage.Final { sent_on: today };\n}\n",
    );
}

#[test]
fn a_variant_without_fields_takes_no_braces() {
    rejects_with_data(
        "fn make() -> Stage {\n  return Stage.NotDue { x: 1i };\n}\n",
        &["types.variant.nofields"],
    );
}

#[test]
fn a_variant_with_fields_needs_them() {
    rejects_with_data(
        "fn make() -> Stage {\n  return Stage.Final;\n}\n",
        &["types.variant.build"],
    );
    rejects_with_data(
        "fn make() -> Stage {\n  return Stage.Final { sent_on: 1i };\n}\n",
        &["types.subtype.none"],
    );
}

#[test]
fn a_generic_variant_with_no_context_needs_type_arguments() {
    rejects(
        "fn make() -> Int {\n  let none = Option.None;\n  return 1i;\n}\n",
        &["types.variant.generic"],
    );
    accepts("fn make() -> Option<Int> {\n  return Option.None;\n}\n");
    accepts("fn make() -> Int {\n  let none = Option.None<Int>;\n  return 1i;\n}\n");
}

#[test]
fn brands_are_built_with_value_and_distinct() {
    rejects_with_data(
        "fn open(due_date: Date) -> Invoice {\n  return Invoice { id: \"inv_7\", amount: 1.0d, due_date, disputed: false };\n}\n",
        &["types.brand.distinct"],
    );
    accepts_with_data(
        "fn id_of(text: String) -> InvoiceId {\n  return InvoiceId { value: text };\n}\n\nfn text_of(id: InvoiceId) -> String {\n  return id.value;\n}\n",
    );
}

#[test]
fn a_brand_wraps_any_type_but_a_function_type_and_takes_no_parameters() {
    accepts_with_data(
        "type Deadline = brand Date;\ntype Tags = brand Array<String>;\ntype Prices = brand Map<String, Decimal>;\ntype Pair = { low: Int, high: Int };\ntype Span = brand Pair;\ntype Choice = | Yes | No { reason: String };\ntype Answer = brand Choice;\n",
    );
    rejects(
        "type Handler = brand (Int) => Int;\n",
        &["types.brand.inner"],
    );
    rejects("type Wrapped<T> = brand T;\n", &["types.brand.inner"]);
}

#[test]
fn a_spread_that_copies_no_field_breaks_the_spread_rule() {
    let record = "type Pair = { low: Int, high: Int };\n";
    accepts_with_data(&format!(
        "{record}fn raise(pair: Pair) -> Pair {{\n  return Pair {{ high: 9i, ...pair }};\n}}\n"
    ));
    rejects(
        &format!(
            "{record}fn same(pair: Pair) -> Pair {{\n  return Pair {{ low: 1i, high: 2i, ...pair }};\n}}\n"
        ),
        &["types.record.spread.form"],
    );
}

#[test]
fn a_statement_after_fail_breaks_the_unreachable_rule() {
    let refused = "type Refused =\n  | Declined;\n\n";
    rejects(
        &format!(
            "{refused}fails Refused\nfn stop() -> Unit {{\n  fail Refused.Declined;\n  fail Refused.Declined;\n}}\n"
        ),
        &["failures.fail.unreachable"],
    );
    accepts_with_data(&format!(
        "{refused}fails Refused\nfn stop() -> Unit {{\n  fail Refused.Declined;\n}}\n"
    ));
}

#[test]
fn an_opaque_sum_is_built_only_in_its_module_and_matched_anywhere() {
    let stages = "opaque type Stage = | Draft | Sent { day: Int };\n\nfn Stage.sent(day: Int) -> Stage {\n  return Stage.Sent { day };\n}\n";
    let matching = "fn day_of(stage: Stage) -> Int {\n  return match stage {\n    Stage.Draft => 0i,\n    Stage.Sent { day } => day,\n  };\n}\n";
    let building = "fn assume() -> Stage {\n  return Stage.Sent { day: 1i };\n}\n";
    let building_plain = "fn assume() -> Stage {\n  return Stage.Draft;\n}\n";
    let outcome = check_files(&[
        ("billing/stages/a.tero", stages),
        ("billing/reminders/a.tero", matching),
    ]);
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    for building in [building, building_plain] {
        let outcome = check_files(&[
            ("billing/stages/a.tero", stages),
            ("billing/reminders/a.tero", building),
        ]);
        assert_eq!(
            outcome.rules(),
            ["[types.opaque.build]"],
            "{}",
            outcome.render()
        );
    }
}

#[test]
fn opaque_types_are_built_only_in_their_module() {
    let invoices = "opaque type ValidInvoice = { id: String, amount: Decimal };\n\nfn ValidInvoice.make(id: String) -> ValidInvoice {\n  return ValidInvoice { id, amount: 1.0d };\n}\n";
    let reminders_ok =
        "fn amount_of(invoice: ValidInvoice) -> Decimal {\n  return invoice.amount;\n}\n";
    let reminders_build =
        "fn assume(id: String) -> ValidInvoice {\n  return ValidInvoice { id, amount: 1.0d };\n}\n";
    let reminders_spread = "fn rebuild(invoice: ValidInvoice) -> ValidInvoice {\n  return ValidInvoice { amount: 2.0d, ...invoice };\n}\n";
    let outcome = check_files(&[
        ("billing/invoices/a.tero", invoices),
        ("billing/reminders/a.tero", reminders_ok),
    ]);
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let outcome = check_files(&[
        ("billing/invoices/a.tero", invoices),
        ("billing/reminders/a.tero", reminders_build),
    ]);
    assert_eq!(
        outcome.rules(),
        ["[types.opaque.build]"],
        "{}",
        outcome.render()
    );
    let outcome = check_files(&[
        ("billing/invoices/a.tero", invoices),
        ("billing/reminders/a.tero", reminders_spread),
    ]);
    assert_eq!(
        outcome.rules(),
        ["[types.opaque.spread]"],
        "{}",
        outcome.render()
    );
}

#[test]
fn generic_types_need_all_their_arguments() {
    rejects(
        "type Page<T> = { items: Array<T> };\n\nfn items(page: Page) -> Int {\n  return 1i;\n}\n",
        &["types.generic.args.complete"],
    );
    rejects(
        "fn items(page: Option<Int, Int>) -> Int {\n  return 1i;\n}\n",
        &["types.generic.args.complete"],
    );
    accepts(
        "type Page<T> = { items: Array<T> };\n\nfn items<T>(page: Page<T>) -> Array<T> {\n  return page.items;\n}\n",
    );
}

#[test]
fn generic_code_cannot_call_per_type_behaviour() {
    rejects(
        "fn label<T>(item: T) -> String {\n  return T.label(item);\n}\n",
        &["types.generic.noclass"],
    );
}

#[test]
fn type_arguments_are_inferred_or_written() {
    rejects(
        "fn make() -> Int {\n  let items = Array.empty();\n  return 1i;\n}\n",
        &["types.generic.infer"],
    );
    accepts(
        "fn make() -> Int {\n  let items = Array.empty<Int>();\n  return Array.length(items);\n}\n",
    );
    accepts("fn make() -> Array<Int> {\n  return Array.empty();\n}\n");
    rejects(
        "fn make() -> Int {\n  let items = Array.empty<Int, Int>();\n  return 1i;\n}\n",
        &["types.generic.args.complete"],
    );
}

#[test]
fn explicit_type_arguments_on_a_record_value_are_undecided() {
    rejects(
        "type Page<T> = { items: Array<T> };\n\nfn make() -> Page<Int> {\n  return Page<Int> { items: [] };\n}\n",
        &["types.generic.explicit undecided"],
    );
}

#[test]
fn equality_on_a_type_parameter_is_checked_at_every_use() {
    let generic = "fn same<T>(first: T, second: T) -> Bool {\n  return first == second;\n}\n";
    accepts(&format!(
        "{generic}\nfn use_int() -> Bool {{\n  return same(1i, 2i);\n}}\n"
    ));
    rejects(
        &format!(
            "{generic}\nfn use_function(check: (Int) => Bool) -> Bool {{\n  return same(check, check);\n}}\n"
        ),
        &["types.generic.equality"],
    );
}

#[test]
fn an_obligation_moves_to_the_caller_until_a_concrete_use() {
    let source = "fn same<T>(first: T, second: T) -> Bool {\n  return first == second;\n}\n\nfn wrap<U>(first: U, second: U) -> Bool {\n  return same(first, second);\n}\n\nfn bad(check: (Int) => Bool) -> Bool {\n  return wrap(check, check);\n}\n";
    rejects(source, &["types.generic.equality"]);
}

#[test]
fn a_value_is_not_an_option() {
    rejects_with_data(
        "fn find(invoice: Invoice) -> Option<Invoice> {\n  return invoice;\n}\n",
        &["types.option.wrap"],
    );
    accepts_with_data(
        "fn find(invoice: Invoice) -> Option<Invoice> {\n  return Option.Some { value: invoice };\n}\n",
    );
}

#[test]
fn collection_items_share_one_type() {
    rejects(
        "fn amounts() -> Array<Decimal> {\n  return [1.0d, 2.0f];\n}\n",
        &["types.collection.items"],
    );
    rejects(
        "fn keys() -> Map<String, Int> {\n  return #{ \"a\": 1i, \"b\": 2.0f };\n}\n",
        &["types.collection.items"],
    );
    accepts(
        "type Prices = { currencies: Set<String>, rates: Map<String, Decimal>, amounts: Array<Decimal> };\n\nfn prices(amount: Decimal) -> Prices {\n  return Prices { currencies: #[\"EUR\", \"USD\"], rates: #{ \"price\": 10.0d }, amounts: [...[], amount] };\n}\n",
    );
}

#[test]
fn an_empty_collection_needs_its_type_from_context() {
    accepts(
        "type Prices = { amounts: Array<Decimal>, rates: Map<String, Decimal>, names: Set<String> };\n\nfn empty() -> Prices {\n  return Prices { amounts: [], rates: #{}, names: #[] };\n}\n",
    );
    rejects(
        "fn make() -> Int {\n  let items = [];\n  return 1i;\n}\n",
        &["types.collection.empty.literal"],
    );
    rejects(
        "fn make() -> Int {\n  let rates = #{};\n  return 1i;\n}\n",
        &["types.collection.empty.literal"],
    );
}

#[test]
fn a_map_key_cannot_hold_a_function() {
    rejects(
        "type Table = { rows: Map<(Int) => Int, Int> };\n",
        &["types.map.key"],
    );
    rejects(
        "fn make() -> Int {\n  let items = #[(value) => value + 1i];\n  return 1i;\n}\n",
        &["types.map.key"],
    );
    accepts("type Table = { rows: Map<String, (Int) => Int> };\n");
}

#[test]
fn a_zero_literal_is_not_a_non_zero() {
    accepts("fn half(total: Int) -> Int {\n  return total / 2i;\n}\n");
    rejects(
        "fn half(total: Int) -> Int {\n  return total / 0i;\n}\n",
        &["types.nonzero.literal"],
    );
    accepts("fn rest(total: Int) -> Int {\n  return Int.remainder(total, 2i);\n}\n");
    rejects(
        "fn rest(total: Int) -> Int {\n  return Int.remainder(total, 0i);\n}\n",
        &["types.nonzero.literal"],
    );
}

#[test]
fn a_minus_before_a_non_zero_number_literal_is_part_of_the_literal() {
    accepts("fn half(total: Int) -> Int {\n  return total / -2i;\n}\n");
    accepts("fn half(total: Float) -> Float {\n  return total / -2.5f;\n}\n");
    accepts("fn half(total: Decimal) -> Decimal {\n  return total / -2.50d;\n}\n");
    accepts("fn rest() -> Int {\n  return Int.remainder(-7i, -2i);\n}\n");
    accepts(
        "fn divide<T>(value: NonZero<T>) -> Unit {\n  let _ = value;\n}\n\nfn call() -> Unit {\n  divide(-3i);\n  divide(-1.5d);\n}\n",
    );
    accepts("fn spaced(total: Int) -> Int {\n  return total / (-2i);\n}\n");
}

#[test]
fn a_negative_zero_or_a_spaced_minus_is_not_a_non_zero_literal() {
    rejects(
        "fn half(total: Int) -> Int {\n  return total / -0i;\n}\n",
        &["types.nonzero.literal"],
    );
    rejects(
        "fn half(total: Float) -> Float {\n  return total / -0.0f;\n}\n",
        &["types.nonzero.literal"],
    );
    rejects(
        "fn half(total: Decimal) -> Decimal {\n  return total / -0.00d;\n}\n",
        &["types.nonzero.literal"],
    );
    rejects(
        "fn half(total: Int) -> Int {\n  return total / - 2i;\n}\n",
        &["expressions.arithmetic.divisor"],
    );
    rejects(
        "fn rest() -> Int {\n  return Int.remainder(7i, - 2i);\n}\n",
        &["types.subtype.none"],
    );
}

#[test]
fn non_zero_of_another_type_breaks_the_rule() {
    rejects(
        "fn bad(value: NonZero<String>) -> Int {\n  return 1i;\n}\n",
        &["types.nonzero.args"],
    );
}

#[test]
fn unions_hold_distinct_sum_types() {
    accepts_with_data(
        "type Other = | Gone;\n\ntype Outcome = { placed: Result<Unit, MailFailure | Other> };\n",
    );
    rejects_with_data(
        "type Outcome = { placed: Result<Unit, MailFailure | String> };\n",
        &["failures.union.members"],
    );
    rejects_with_data(
        "type Outcome = { placed: Result<Unit, MailFailure | MailFailure> };\n",
        &["failures.union.identity"],
    );
    rejects_with_data(
        "type Outcome = { placed: Array<MailFailure | Stage> };\n",
        &["failures.union.where"],
    );
}

#[test]
fn a_declared_function_is_not_a_value() {
    rejects(
        "fn double(value: Int) -> Int {\n  return value + value;\n}\n\nfn run(items: Array<Int>) -> Array<Int> {\n  return Array.map(items, double);\n}\n",
        &["expressions.call.function_value"],
    );
}

#[test]
fn constants_have_types_and_can_be_read() {
    accepts(
        "let max_attempts = 3i;\nlet retry_delay = Duration.seconds(5i);\n\nfn attempts() -> Int {\n  return max_attempts;\n}\n",
    );
}

#[test]
fn time_fields_are_read_through_the_library_table() {
    accepts("fn year_of(date: Date) -> Int {\n  return date.year;\n}\n");
    rejects(
        "fn year_of(date: Date) -> Int {\n  return date.century;\n}\n",
        &["expressions.field.record"],
    );
}

#[test]
fn a_time_value_is_not_built_with_record_syntax() {
    rejects(
        "fn first_of_month(date: Date) -> Date {\n  return Date { day: 1i, ...date };\n}\n",
        &["prelude.time.fields"],
    );
}

#[test]
fn a_compare_function_gives_an_ordering() {
    accepts_with_data(
        "fn by_due_date(invoices: Array<Invoice>) -> Array<Invoice> {\n  return Array.sort(invoices, (first, second) => Date.compare(first.due_date, second.due_date));\n}\n",
    );
    rejects_with_data(
        "fn by_due_date(invoices: Array<Invoice>) -> Array<Invoice> {\n  return Array.sort(invoices, (first, second) => first.due_date < second.due_date);\n}\n",
        &["prelude.ordering.compare"],
    );
}

#[test]
fn a_brand_is_built_with_one_value_field() {
    rejects_with_data(
        "fn make(text: String) -> InvoiceId {\n  return InvoiceId { text };\n}\n",
        &["types.brand.build"],
    );
    rejects_with_data(
        "fn make() -> InvoiceId {\n  return InvoiceId { };\n}\n",
        &["types.brand.build"],
    );
}

#[test]
fn a_literal_key_given_twice_breaks_the_rule() {
    rejects(
        "fn make() -> Map<String, Int> {\n  return #{ \"a\": 1i, \"a\": 2i };\n}\n",
        &["types.map.duplicate"],
    );
    rejects(
        "fn make() -> Set<Int> {\n  return #[1i, 2i, 1i];\n}\n",
        &["types.map.duplicate"],
    );
    accepts(
        "fn make(first: String, second: String) -> Map<String, Int> {\n  return #{ first: 1i, second: 2i };\n}\n",
    );
}
