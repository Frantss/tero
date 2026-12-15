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
fn a_variant_spread_marks_the_source_even_for_the_same_variant() {
    let outcome = support::check_source(
        "fn copy(value: Int) -> Option<Int> {\n  return Option.Some { ...Option.Some { value } };\n}\n",
    );
    let [diagnostic] = outcome.diagnostics.as_slice() else {
        panic!("expected one diagnostic: {}", outcome.render());
    };
    assert_eq!(
        diagnostic.code,
        tero_base::Code::Rule(tero_rules::types::variant::SPREAD)
    );
    let span = diagnostic.span;
    let file = outcome.sources.get(span.file);
    assert_eq!(
        &file.text[span.start as usize..span.end as usize],
        "...Option.Some { value }"
    );
}

#[test]
fn a_variant_rebuild_allows_pattern_rest_shorthand_and_nested_record_spread() {
    accepts(
        "type PostalAddress = { city: String, street: String };
type Order = | Pending | Sent { day: Int, address: PostalAddress };

fn redirect(order: Order, city: String, day: Int) -> Order {
  return match order {
    Order.Pending => Order.Pending,
    Order.Sent { address, ... } => Order.Sent { day, address: PostalAddress { city, ...address } },
  };
}
",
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

const EXPLICIT: &str = "types.generic.explicit";
const SHELF: &str = "type Shelf<T> = { label: String };\ntype Page<T> = { items: Array<T>, next: Option<String> };\n";

#[test]
fn type_arguments_are_written_where_nothing_else_gives_them() {
    for body in [
        "let none = Array.empty<Int>();\n  return Array.length(none);",
        "let none = Option.None<Int>;\n  return match none { Option.None => 0i, Option.Some { value } => value };",
        "let shelf = Shelf<Int> { label: \"x\" };\n  return String.length(shelf.label);",
        "let page = Page<Int> { items: [], next: Option.None };\n  return Array.length(page.items);",
        "let counts = Map.empty<String, Int>();\n  return Map.size(counts);",
    ] {
        accepts(&format!("{SHELF}fn check() -> Int {{\n  {body}\n}}\n"));
    }
}

#[test]
fn type_arguments_the_site_already_fixes_are_a_compile_error() {
    let cases = [
        "fn check() -> Array<Int> {\n  return Array.empty<Int>();\n}\n",
        "fn check() -> Option<Int> {\n  return Option.None<Int>;\n}\n",
        "fn check() -> Shelf<Int> {\n  return Shelf<Int> { label: \"x\" };\n}\n",
        "fn check() -> Page<Int> {\n  return Page<Int> { items: [], next: Option.None };\n}\n",
        "fn check(items: Array<Int>) -> Option<Int> {\n  return Array.get<Int>(items, 0i);\n}\n",
        "fn check() -> Array<Int> {\n  return Array.append(Array.empty<Int>(), 1i);\n}\n",
        "fn check() -> Map<String, Int> {\n  return Map.insert(Map.empty<String, Int>(), \"a\", 1i);\n}\n",
        "fn take(items: Array<Int>) -> Int {\n  return Array.length(items);\n}\nfn check() -> Int {\n  return take(Array.empty<Int>());\n}\n",
        "fn check(flag: Bool) -> Array<Int> {\n  return match flag {\n    true => Array.empty<Int>(),\n    false => [1i],\n  };\n}\n",
    ];
    for source in cases {
        rejects(&format!("{SHELF}{source}"), &[EXPLICIT]);
    }
}

#[test]
fn a_later_use_does_not_fix_the_type_arguments_written_at_a_site() {
    accepts(
        "fn check() -> Int {\n  let none = Array.empty<Int>();\n  let more = Array.append(none, 1i);\n  return Array.length(more);\n}\n",
    );
    accepts("fn check() -> Array<Int> {\n  let none = Array.empty<Int>();\n  return none;\n}\n");
}

#[test]
fn a_site_writes_all_its_type_arguments_or_none() {
    rejects(
        "fn check() -> Int {\n  let counts = Map.empty<String>();\n  return Map.size(counts);\n}\n",
        &["types.generic.args.complete"],
    );
    rejects(
        &format!(
            "{SHELF}fn check() -> Int {{\n  let shelf = Shelf<Int, Int> {{ label: \"x\" }};\n  return 0i;\n}}\n"
        ),
        &["types.generic.args.complete"],
    );
}

#[test]
fn written_type_arguments_that_disagree_with_the_site_are_a_type_error() {
    rejects(
        "fn check() -> Array<Int> {\n  return Array.empty<String>();\n}\n",
        &["types.subtype.none"],
    );
}

const LINES: &str = "type Line = { amount: Decimal };\n";
const RUN: &str = "fn run<T>(act: (T) => Int, last: Int) -> Int {\n  return last;\n}\n\n";

#[test]
fn a_function_value_that_inference_types_alone_makes_written_arguments_redundant() {
    accepts(&format!(
        "{LINES}fn check(lines: Array<Line>) -> Int {{\n  let amounts = Array.map(lines, (line) => line.amount);\n  return Array.length(amounts);\n}}\n"
    ));
    rejects(
        &format!(
            "{LINES}fn check(lines: Array<Line>) -> Int {{\n  let amounts = Array.map<Line, Decimal>(lines, (line) => line.amount);\n  return Array.length(amounts);\n}}\n"
        ),
        &[EXPLICIT],
    );
    rejects(
        "fn check() -> Int {\n  let none = Array.empty<Int>();\n  let more = Array.map<Int, Int>(none, (item) => item + 1i);\n  return Array.length(more);\n}\n",
        &[EXPLICIT],
    );
    accepts(&format!(
        "{RUN}fn check() -> Int {{\n  return run((item) => String.length(Int.to_string(item)), 1i);\n}}\n"
    ));
    rejects(
        &format!(
            "{RUN}fn check() -> Int {{\n  return run<Int>((item) => String.length(Int.to_string(item)), 1i);\n}}\n"
        ),
        &[EXPLICIT],
    );
}

#[test]
fn a_function_value_that_needs_a_type_nothing_else_gives_takes_it_from_the_written_arguments() {
    accepts(&format!(
        "{RUN}fn check() -> Int {{\n  return run<Int>((item) => 0i, 1i);\n}}\n"
    ));
    rejects(
        &format!("{RUN}fn check() -> Int {{\n  return run((item) => 0i, 1i);\n}}\n"),
        &["types.generic.infer"],
    );
    accepts(&format!(
        "{RUN}fn check() -> Int {{\n  return run((item) => item + 1i, 1i);\n}}\n"
    ));
    rejects(
        &format!("{RUN}fn check() -> Int {{\n  return run<Int>((item) => item + 1i, 1i);\n}}\n"),
        &[EXPLICIT],
    );
    accepts(&format!(
        "{LINES}{RUN}fn check() -> Int {{\n  return run<Line>((line) => String.length(Decimal.to_string(line.amount)), 1i);\n}}\n"
    ));
    rejects(
        &format!(
            "{LINES}{RUN}fn check() -> Int {{\n  return run((line) => String.length(Decimal.to_string(line.amount)), 1i);\n}}\n"
        ),
        &["types.generic.infer"],
    );
}

#[test]
fn a_function_value_bound_by_let_has_no_context_and_written_arguments_at_a_later_call_do_not_give_one()
 {
    for call in [
        "Array.map(lines, amount_of)",
        "Array.map<Line, Decimal>(lines, amount_of)",
    ] {
        rejects(
            &format!(
                "{LINES}fn check(lines: Array<Line>) -> Int {{\n  let amount_of = (line) => line.amount;\n  let amounts = {call};\n  return Array.length(amounts);\n}}\n"
            ),
            &["expressions.function.inference_fails"],
        );
    }
}

#[test]
fn written_arguments_that_disagree_with_a_function_value_are_a_type_error() {
    rejects(
        &format!(
            "{LINES}fn check(lines: Array<Line>) -> Int {{\n  let amounts = Array.map<Line, Int>(lines, (line) => line.amount);\n  return Array.length(amounts);\n}}\n"
        ),
        &["types.conversion.none"],
    );
}

#[test]
fn a_function_value_in_an_argument_of_a_site_that_writes_type_arguments_is_read_once() {
    accepts(&format!(
        "{RUN}fn check() -> Int {{\n  return run<Int>((item) => run<Int>((inner) => 0i, 1i), 2i);\n}}\n"
    ));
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
