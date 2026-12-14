mod support;

use tero_base::{CalendarDate, Decimal, DurationValue, TimeOfDay, TimeValue, Value};
use tero_resolve::DefKind;

use support::{Outcome, check_files, check_source};

const COMPILE_TIME: &str = "[bindings.constant.compile_time]";
const VALUE: &str = "[bindings.constant.value]";
const PRECISION: &str = "[types.decimal.precision] unsupported";
const FLOAT_TEXT: &str = "[lexical.interpolation.text] unsupported";
const COLLECTIONS: &str = "[expressions.comparison.collections] undecided";
const DUPLICATE: &str = "[types.map.duplicate] undecided";

fn value_in(outcome: &Outcome, name: &str) -> Option<Value> {
    let def = outcome
        .resolved
        .defs
        .iter()
        .find(|def| def.kind == DefKind::Constant && def.name == name)?;
    outcome.typed.constants.get(&def.id).cloned()
}

const UNLISTED: &str = "[bindings.constant.value] unsupported";

fn rules_without_unlisted(outcome: &Outcome) -> Vec<String> {
    outcome
        .rules()
        .into_iter()
        .filter(|rule| rule != UNLISTED)
        .collect()
}

fn only(source: &str, name: &str) -> Value {
    let outcome = check_source(source);
    assert_eq!(
        rules_without_unlisted(&outcome),
        Vec::<String>::new(),
        "{}",
        outcome.render()
    );
    value_in(&outcome, name).unwrap_or_else(|| panic!("no value for {name}"))
}

fn rejects(source: &str, expected: &[&str]) {
    let outcome = check_source(source);
    assert_eq!(
        rules_without_unlisted(&outcome),
        expected,
        "{}",
        outcome.render()
    );
}

fn text(value: &str) -> Value {
    Value::String(value.to_string())
}

fn decimal(negative: bool, coefficient: u128, scale: u8) -> Value {
    Value::Decimal(Decimal {
        negative,
        coefficient,
        scale,
    })
}

fn date(year: i32, month: u8, day: u8) -> Value {
    Value::Time(TimeValue::Date(CalendarDate { year, month, day }))
}

fn duration(set: impl FnOnce(&mut DurationValue)) -> Value {
    let mut value = DurationValue::default();
    set(&mut value);
    Value::Time(TimeValue::Duration(value))
}

#[test]
fn a_constant_is_built_from_literals_constructors_constants_and_pure_prelude_calls() {
    let source = "type Invoice = {\n  id: String,\n  amount: Decimal,\n};\nlet base = 100.0d;\nlet invoice = Invoice { id: \"a\", amount: base };\nlet total = Decimal.round(invoice.amount * 1.21d, 1i);\nlet ids = [invoice.id, \"b\"];\nlet count = Array.length(ids);\n";
    assert_eq!(only(source, "total"), decimal(false, 1210, 1));
    assert_eq!(only(source, "count"), Value::Int(2));
    assert_eq!(
        only(source, "invoice"),
        Value::Record(vec![text("a"), decimal(false, 1000, 1)])
    );
}

#[test]
fn a_constant_cannot_call_a_user_function() {
    rejects(
        "fn twice(value: Int) -> Int {\n  return value + value;\n}\nlet four = twice(2i);\n",
        &[VALUE],
    );
}

#[test]
fn a_constant_cannot_call_a_capability_operation() {
    let source = "from \"@tero/host\" import { Clock };\nlet madrid = TimeZone.from(\"Europe/Madrid\");\nlet today = Clock.date(madrid);\n";
    rejects(source, &[VALUE]);
}

#[test]
fn a_constant_cannot_hold_a_function_value_or_a_match() {
    rejects(
        "let doubled = Array.map([1i, 2i], (item) => item + item);\n",
        &[VALUE],
    );
    rejects(
        "let flag = match 1i {\n  1i => true,\n  _ => false,\n};\n",
        &[VALUE],
    );
}

#[test]
fn a_constant_that_calls_a_prelude_function_that_can_fail_needs_no_try() {
    assert_eq!(
        only("let madrid = TimeZone.from(\"Europe/Madrid\");\n", "madrid"),
        Value::Time(TimeValue::TimeZone("Europe/Madrid".to_string()))
    );
}

#[test]
fn a_call_that_fails_while_compiling_is_a_compile_error() {
    rejects(
        "let madrid = TimeZone.from(\"Europe/Madird\");\n",
        &[COMPILE_TIME],
    );
}

#[test]
fn constants_that_refer_to_each_other_in_a_cycle_are_one_compile_error() {
    rejects(
        "let first = second;\nlet second = first;\n",
        &[COMPILE_TIME],
    );
    rejects("let only = only;\n", &[COMPILE_TIME]);
    rejects(
        "let first = second + 1i;\nlet second = third;\nlet third = first;\nlet fine = 1i;\n",
        &[COMPILE_TIME],
    );
}

#[test]
fn a_constant_uses_a_constant_that_is_declared_later() {
    assert_eq!(
        only("let total = base + 1i;\nlet base = 41i;\n", "total"),
        Value::Int(42)
    );
}

#[test]
fn a_failing_constant_is_reported_once_for_each_constant_that_uses_it() {
    rejects(
        "let bad = 9_223_372_036_854_775_807i + 1i;\nlet worse = bad + 1i;\n",
        &[COMPILE_TIME],
    );
}

#[test]
fn int_overflow_in_a_constant_is_reported_for_every_operator() {
    for source in [
        "let value = 9_223_372_036_854_775_807i + 1i;\n",
        "let value = -9_223_372_036_854_775_807i - 2i;\n",
        "let value = 4_611_686_018_427_387_904i * 2i;\n",
        "let value = -(-9_223_372_036_854_775_807i - 1i);\n",
        "let value = Int.abs(-9_223_372_036_854_775_807i - 1i);\n",
        "let value = Int.sum([9_223_372_036_854_775_807i, 1i]);\n",
    ] {
        rejects(source, &[COMPILE_TIME]);
    }
}

#[test]
fn int_arithmetic_rounds_division_toward_zero() {
    let source = "let a = 7i / 2i;\nlet b = -7i / 2i;\nlet c = Int.remainder(-7i, 2i);\nlet d = 2i * 3i - 4i;\n";
    assert_eq!(only(source, "a"), Value::Int(3));
    assert_eq!(only(source, "b"), Value::Int(-3));
    assert_eq!(only(source, "c"), Value::Int(-1));
    assert_eq!(only(source, "d"), Value::Int(2));
}

#[test]
fn decimal_constants_keep_their_scale_and_compare_by_value() {
    let source = "let a = 2.50d + 1.5d;\nlet b = 2.5d == 2.50d;\nlet c = 1.0d / 3.0d;\nlet d = 2.5d < 2.51d;\nlet e = -2.50d;\n";
    assert_eq!(only(source, "a"), decimal(false, 400, 2));
    assert_eq!(only(source, "b"), Value::Bool(true));
    assert_eq!(
        only(source, "c"),
        decimal(false, 3_333_333_333_333_333_333_333_333_333, 28)
    );
    assert_eq!(only(source, "d"), Value::Bool(true));
    assert_eq!(only(source, "e"), decimal(true, 250, 2));
}

#[test]
fn decimal_rounding_functions_follow_the_reference_examples() {
    let source = "let a = Decimal.round(2.345d, 2i);\nlet b = Decimal.round(2.5d, 2i);\nlet c = Decimal.floor(2.7d);\nlet d = Decimal.to_int(2.00d);\nlet e = Decimal.to_int(2.5d);\nlet f = Decimal.to_string(Decimal.floor(2.7d));\n";
    assert_eq!(only(source, "a"), decimal(false, 234, 2));
    assert_eq!(only(source, "b"), decimal(false, 250, 2));
    assert_eq!(only(source, "c"), decimal(false, 2, 0));
    assert_eq!(
        only(source, "d"),
        Value::Variant {
            index: 0,
            fields: vec![Value::Int(2)]
        }
    );
    assert_eq!(
        only(source, "e"),
        Value::Variant {
            index: 1,
            fields: vec![]
        }
    );
    assert_eq!(only(source, "f"), text("2"));
}

#[test]
fn decimal_text_and_parse_keep_the_scale() {
    let source = "let a = Decimal.to_string(2.50d);\nlet b = Decimal.parse(\"2.50\");\nlet c = Decimal.parse(\"2.5e3\");\nlet d = Int.to_decimal(7i);\nlet e = Decimal.sum([1.5d, 2.25d]);\nlet f = Decimal.sum(Array.empty<Decimal>());\n";
    assert_eq!(only(source, "a"), text("2.50"));
    assert_eq!(
        only(source, "b"),
        Value::Variant {
            index: 0,
            fields: vec![decimal(false, 250, 2)]
        }
    );
    assert_eq!(
        only(source, "c"),
        Value::Variant {
            index: 1,
            fields: vec![]
        }
    );
    assert_eq!(only(source, "d"), decimal(false, 7, 0));
    assert_eq!(only(source, "e"), decimal(false, 375, 2));
    assert_eq!(only(source, "f"), decimal(false, 0, 1));
}

#[test]
fn a_decimal_result_too_large_to_fit_is_a_compile_error() {
    rejects(
        "let big = 99_999_999_999_999_999_999_999_999.9d * 1_000.0d;\n",
        &[COMPILE_TIME],
    );
    rejects(
        "let big = 99_999_999_999_999_999_999_999_999.9d * 99_999_999_999_999_999_999_999_999.9d;\n",
        &[COMPILE_TIME],
    );
    rejects(
        "let edge = 99_999_999_999_999_999_999_999_999.99d + 0.01d;\n",
        &[PRECISION],
    );
    assert_eq!(
        only(
            "let edge = 9_999_999_999_999_999_999_999_999.99d + 0.01d;\n",
            "edge"
        ),
        decimal(false, 1_000_000_000_000_000_000_000_000_000, 2)
    );
    rejects("let rounded = Decimal.round(1.5d, 29i);\n", &[COMPILE_TIME]);
}

#[test]
fn a_decimal_result_with_a_scale_above_28_is_unsupported_until_the_owner_decides() {
    rejects("let third = 1.0d / 30.0d;\n", &[PRECISION]);
    rejects(
        "let tiny = 0.0000000000000000000000000001d * 0.5d;\n",
        &[PRECISION],
    );
}

#[test]
fn interpolation_prints_each_printable_value_as_the_reference_says() {
    let source = "type Euros = brand Decimal;\nlet count = -42i;\nlet price = 2.50d;\nlet paid = true;\nlet name = \"Tero\";\nlet cost = Euros { value: 12.0d };\nlet due = @2026-12-14;\nlet label = \"{count} {price} {paid} {name} {cost} {due}\";\n";
    assert_eq!(
        only(source, "label"),
        text("-42 2.50 true Tero 12.0 2026-12-14")
    );
}

#[test]
fn interpolation_reads_a_field_path_of_a_constant() {
    let source = "type Invoice = {\n  id: String,\n  amount: Decimal,\n};\nlet invoice = Invoice { id: \"inv_7\", amount: 20.00d };\nlet notice = \"{invoice.id} owes {invoice.amount}\";\n";
    assert_eq!(only(source, "notice"), text("inv_7 owes 20.00"));
}

#[test]
fn a_float_prints_the_shortest_text_where_the_form_is_not_in_question() {
    let source = "let ratio = 1.5f;\nlet small = 0.1f;\nlet shown = \"{ratio} {small}\";\nlet again = Float.to_string(0.25f);\n";
    assert_eq!(only(source, "shown"), text("1.5 0.1"));
    assert_eq!(only(source, "again"), text("0.25"));
}

#[test]
fn a_float_whose_text_form_the_reference_leaves_open_is_unsupported() {
    rejects(
        "let whole = 2.0f;\nlet shown = \"{whole}\";\n",
        &[FLOAT_TEXT],
    );
    rejects(
        "let far = 1.0e21f;\n",
        &["[lexical.number.exponent] undecided"],
    );
    rejects(
        "let nan = Float.sqrt(-1.0f);\nlet shown = \"{nan}\";\n",
        &[FLOAT_TEXT],
    );
    rejects("let text = Float.to_string(100.0f);\n", &[FLOAT_TEXT]);
}

#[test]
fn float_functions_are_ieee_and_the_platform_dependent_ones_are_unsupported() {
    let source = "let root = Float.sqrt(16.0f);\nlet up = Float.round(2.5f);\nlet down = Float.round(-2.5f);\nlet whole = Float.to_int(2.0f);\nlet part = Float.to_int(2.5f);\nlet order = Float.compare(0.0f, -0.0f);\nlet sign = Float.sign(-3.5f);\n";
    assert_eq!(only(source, "root"), Value::Float(4.0));
    assert_eq!(only(source, "up"), Value::Float(3.0));
    assert_eq!(only(source, "down"), Value::Float(-3.0));
    assert_eq!(
        only(source, "whole"),
        Value::Variant {
            index: 0,
            fields: vec![Value::Int(2)]
        }
    );
    assert_eq!(
        only(source, "part"),
        Value::Variant {
            index: 1,
            fields: vec![]
        }
    );
    assert_eq!(
        only(source, "order"),
        Value::Variant {
            index: 2,
            fields: vec![]
        }
    );
    assert_eq!(only(source, "sign"), Value::Float(-1.0));
    rejects(
        "let value = Float.exp(1.0f);\n",
        &["[bindings.constant.compile_time] unsupported"],
    );
}

#[test]
fn float_comparison_follows_ieee_754() {
    let source = "let nan = Float.sqrt(-1.0f);\nlet same = nan == nan;\nlet different = nan != nan;\nlet less = nan < 1.0f;\nlet zeros = 0.0f == -0.0f;\n";
    assert_eq!(only(source, "same"), Value::Bool(false));
    assert_eq!(only(source, "different"), Value::Bool(true));
    assert_eq!(only(source, "less"), Value::Bool(false));
    assert_eq!(only(source, "zeros"), Value::Bool(true));
}

#[test]
fn string_functions_work_on_code_points() {
    let source = "let length = String.length(\"año\");\nlet parts = String.split(\"a,,b\", \",\");\nlet cut = String.slice(\"año\", 1i, 9i);\nlet joined = String.join([\"a\", \"b\"], \"-\");\nlet trimmed = String.trim(\"  x \");\nlet upper = String.to_upper(\"abc\");\nlet padded = String.replace(\"ab\", \"\", \"-\");\nlet repeated = String.repeat(\"ab\", 3i);\n";
    assert_eq!(only(source, "length"), Value::Int(3));
    assert_eq!(
        only(source, "parts"),
        Value::Array(vec![text("a"), text(""), text("b")])
    );
    assert_eq!(only(source, "cut"), text("ño"));
    assert_eq!(only(source, "joined"), text("a-b"));
    assert_eq!(only(source, "trimmed"), text("x"));
    assert_eq!(only(source, "upper"), text("ABC"));
    assert_eq!(only(source, "padded"), text("-a-b-"));
    assert_eq!(only(source, "repeated"), text("ababab"));
    rejects(
        "let upper = String.to_upper(\"straße\");\n",
        &["[bindings.constant.compile_time] unsupported"],
    );
}

#[test]
fn collections_keep_insertion_order_and_replace_in_place() {
    let source = "let map = #{ \"a\": 1i, \"b\": 2i };\nlet grown = Map.insert(map, \"a\", 9i);\nlet entries = Map.entries(grown);\nlet set = Set.insert(#[1i, 2i], 1i);\nlet size = Set.size(Set.insert(set, 3i));\nlet picked = Array.get([10i, 20i], 1i);\nlet outside = Array.get([10i, 20i], -1i);\nlet window = Array.slice([1i, 2i, 3i], -5i, 2i);\n";
    assert_eq!(
        only(source, "entries"),
        Value::Array(vec![
            Value::Record(vec![text("a"), Value::Int(9)]),
            Value::Record(vec![text("b"), Value::Int(2)]),
        ])
    );
    assert_eq!(
        only(source, "set"),
        Value::Set(vec![Value::Int(1), Value::Int(2)])
    );
    assert_eq!(only(source, "size"), Value::Int(3));
    assert_eq!(
        only(source, "picked"),
        Value::Variant {
            index: 0,
            fields: vec![Value::Int(20)]
        }
    );
    assert_eq!(
        only(source, "outside"),
        Value::Variant {
            index: 1,
            fields: vec![]
        }
    );
    assert_eq!(
        only(source, "window"),
        Value::Array(vec![Value::Int(1), Value::Int(2)])
    );
}

#[test]
fn equal_keys_in_a_computed_map_or_set_are_left_undecided() {
    rejects(
        "let first = \"a\";\nlet second = \"a\";\nlet map = #{ first: 1i, second: 2i };\n",
        &[DUPLICATE],
    );
    rejects(
        "let first = 1i;\nlet set = #[first, 1i + 0i];\n",
        &[DUPLICATE],
    );
}

#[test]
fn comparing_arrays_maps_and_sets_is_left_undecided() {
    rejects("let same = [1i] == [1i];\n", &[COLLECTIONS]);
    rejects(
        "let found = Array.contains([[1i]], [1i]);\n",
        &[COLLECTIONS],
    );
}

#[test]
fn library_functions_written_in_tero_run_at_compile_time() {
    let source = "let size = Set.size(Set.from_array(Array.range(0i, 400i)));\nlet found = Array.contains(Array.range(0i, 150i), 149i);\nlet first = Array.first(Array.range(3i, 9i));\nlet fallback = Option.value_or(Int.parse(\"x\"), 8_080i);\nlet parsed = Option.value_or(Int.parse(\"-12\"), 0i);\n";
    assert_eq!(only(source, "size"), Value::Int(400));
    assert_eq!(only(source, "found"), Value::Bool(true));
    assert_eq!(
        only(source, "first"),
        Value::Variant {
            index: 0,
            fields: vec![Value::Int(3)]
        }
    );
    assert_eq!(only(source, "fallback"), Value::Int(8_080));
    assert_eq!(only(source, "parsed"), Value::Int(-12));
}

#[test]
fn a_brand_is_its_wrapped_value_and_adds_like_it() {
    let source = "type Euros = brand Decimal;\nlet price = Euros { value: 2.5d };\nlet total = price + price;\nlet inner = total.value;\n";
    assert_eq!(only(source, "total"), decimal(false, 50, 1));
    assert_eq!(only(source, "inner"), decimal(false, 50, 1));
}

#[test]
fn a_record_spread_replaces_the_named_fields() {
    let source = "type Point = {\n  x: Int,\n  y: Int,\n};\nlet origin = Point { x: 1i, y: 2i };\nlet moved = Point { ...origin, y: 5i };\n";
    assert_eq!(
        only(source, "moved"),
        Value::Record(vec![Value::Int(1), Value::Int(5)])
    );
}

#[test]
fn durations_are_built_unbalanced_and_added_balanced() {
    let source = "let delay = Duration.seconds(5i);\nlet long = Duration.minutes(90i);\nlet sum = Duration.add(Duration.hours(1i), Duration.minutes(30i));\nlet shown = \"{long} {sum} {delay}\";\nlet negative = Duration.negated(delay);\n";
    assert_eq!(only(source, "delay"), duration(|d| d.seconds = 5));
    assert_eq!(
        only(source, "sum"),
        duration(|d| {
            d.hours = 1;
            d.minutes = 30;
        })
    );
    assert_eq!(only(source, "shown"), text("PT90M PT1H30M PT5S"));
    assert_eq!(only(source, "negative"), duration(|d| d.seconds = -5));
}

#[test]
fn duration_comparison_is_by_length_and_equality_by_unit() {
    let source = "let hour = Duration.hours(1i);\nlet minutes = Duration.minutes(60i);\nlet same = hour == minutes;\nlet not_longer = hour <= minutes;\nlet shorter = Duration.seconds(5i) < hour;\n";
    assert_eq!(only(source, "same"), Value::Bool(false));
    assert_eq!(only(source, "not_longer"), Value::Bool(true));
    assert_eq!(only(source, "shorter"), Value::Bool(true));
    rejects(
        "let order = Duration.years(1i) < Duration.days(1i);\n",
        &[COMPILE_TIME],
    );
    rejects(
        "let sum = Duration.add(Duration.years(1i), Duration.days(1i));\n",
        &[COMPILE_TIME],
    );
}

#[test]
fn a_duration_outside_its_limits_is_a_compile_error() {
    rejects(
        "let long = Duration.years(4_294_967_296i);\n",
        &[COMPILE_TIME],
    );
    rejects(
        "let long = Duration.seconds(9_007_199_254_740_992i);\n",
        &[COMPILE_TIME],
    );
}

#[test]
fn dates_add_calendar_units_with_the_day_constrained() {
    let source = "let a = Date.add(@2026-01-31, Duration.months(1i));\nlet b = Date.add(@2028-01-31, Duration.months(1i));\nlet c = Date.subtract(@2026-03-01, Duration.days(1i));\nlet d = Date.until(@2026-01-31, @2026-03-01);\nlet e = Date.add(@2026-12-14, Duration.weeks(2i));\nlet f = Date.add(@2026-12-14, Duration.hours(49i));\n";
    assert_eq!(only(source, "a"), date(2026, 2, 28));
    assert_eq!(only(source, "b"), date(2028, 2, 29));
    assert_eq!(only(source, "c"), date(2026, 2, 28));
    assert_eq!(only(source, "d"), duration(|d| d.days = 29));
    assert_eq!(only(source, "e"), date(2026, 12, 28));
    assert_eq!(only(source, "f"), date(2026, 12, 16));
}

#[test]
fn a_date_outside_the_range_of_its_type_is_a_compile_error() {
    rejects(
        "let late = Date.add(@9999-12-31, Duration.years(300_000i));\n",
        &[COMPILE_TIME],
    );
}

#[test]
fn time_and_date_time_arithmetic_wraps_and_carries() {
    let source = "let a = Time.add(@23:30, Duration.hours(1i));\nlet b = Time.until(@09:00, @17:30);\nlet c = DateTime.add(@2026-12-31T23:00, Duration.hours(2i));\nlet d = DateTime.until(@2026-12-14T09:00, @2026-12-16T08:00);\nlet shown = \"{a} {b} {c} {d}\";\n";
    assert_eq!(
        only(source, "shown"),
        text("00:30:00 PT8H30M 2027-01-01T01:00:00 P1DT23H")
    );
}

#[test]
fn an_instant_takes_exact_time_only() {
    let source = "let later = Instant.add(@2026-12-14T08:00:00Z, Duration.hours(24i));\nlet gap = Instant.until(@2026-12-14T08:00:00Z, @2026-12-14T10:00:00Z);\nlet shown = \"{later} {gap}\";\n";
    assert_eq!(only(source, "shown"), text("2026-12-15T08:00:00Z PT7200S"));
    rejects(
        "let later = Instant.add(@2026-12-14T08:00:00Z, Duration.days(1i));\n",
        &[COMPILE_TIME],
    );
}

#[test]
fn time_fields_read_as_temporal_does() {
    let source = "let due = @2026-12-14T09:30:05.5;\nlet year = due.year;\nlet weekday = due.day_of_week;\nlet week = due.week_of_year;\nlet leap = due.in_leap_year;\nlet milli = due.millisecond;\nlet code = due.month_code;\nlet zone = TimeZone.from(\"UTC\");\nlet id = zone.id;\nlet days = Duration.days(3i).days;\n";
    assert_eq!(only(source, "year"), Value::Int(2026));
    assert_eq!(only(source, "weekday"), Value::Int(1));
    assert_eq!(only(source, "week"), Value::Int(51));
    assert_eq!(only(source, "leap"), Value::Bool(false));
    assert_eq!(only(source, "milli"), Value::Int(500));
    assert_eq!(only(source, "code"), text("M12"));
    assert_eq!(only(source, "id"), text("UTC"));
    assert_eq!(only(source, "days"), Value::Int(3));
}

#[test]
fn time_text_forms_are_temporals_default_to_string() {
    let source = "let a = @2026-12-14;\nlet b = @09:00:30.5;\nlet c = @2026-12-14T09:00;\nlet d = @2026-12-14T08:00:00Z;\nlet e = Duration.hours(2i);\nlet f = TimeZone.from(\"Europe/Madrid\");\nlet shown = \"{a} {b} {c} {d} {e} {f}\";\n";
    assert_eq!(
        only(source, "shown"),
        text("2026-12-14 09:00:30.5 2026-12-14T09:00:00 2026-12-14T08:00:00Z PT2H Europe/Madrid")
    );
}

#[test]
fn time_zone_names_are_checked_against_the_iana_identifiers() {
    for (written, kept) in [
        ("UTC", "UTC"),
        ("europe/madrid", "Europe/Madrid"),
        (
            "America/Argentina/Buenos_Aires",
            "America/Argentina/Buenos_Aires",
        ),
        ("+01:00", "+01:00"),
        ("-0530", "-05:30"),
        ("+01", "+01:00"),
    ] {
        let source = format!("let zone = TimeZone.from(\"{written}\");\n");
        assert_eq!(
            only(&source, "zone"),
            Value::Time(TimeValue::TimeZone(kept.to_string())),
            "{written}"
        );
    }
    for wrong in ["Europe/Madird", "", "+25:00", "+1:00", "Madrid", "UTC+1"] {
        rejects(
            &format!("let zone = TimeZone.from(\"{wrong}\");\n"),
            &[COMPILE_TIME],
        );
    }
}

#[test]
fn operations_that_need_zone_rules_or_read_time_text_are_unsupported() {
    rejects(
        "let meeting = Date.to_zoned_date_time(@2026-12-14, TimeZone.from(\"Europe/Madrid\"), @09:00);\n",
        &["[prelude.time_zone.rules] unsupported"],
    );
    rejects(
        "let due = Date.from(\"2026-12-14\");\n",
        &["[prelude.time.from] unsupported"],
    );
}

#[test]
fn constants_in_one_module_are_visible_to_another_module() {
    let outcome = check_files(&[
        (
            "app/limits.tero",
            "let attempts = 3i;\nlet delay = Duration.seconds(5i);\n",
        ),
        ("app/other.tero", "let doubled = attempts + attempts;\n"),
    ]);
    assert_eq!(
        rules_without_unlisted(&outcome),
        Vec::<String>::new(),
        "{}",
        outcome.render()
    );
    assert_eq!(value_in(&outcome, "doubled"), Some(Value::Int(6)));
}

#[test]
fn a_time_of_day_has_the_text_of_a_temporal_time() {
    let source = "let a = @09:00:30.123456789;\nlet shown = \"{a}\";\n";
    assert_eq!(only(source, "shown"), text("09:00:30.123456789"));
    let _ = TimeOfDay {
        hour: 0,
        minute: 0,
        second: 0,
        nanosecond: 0,
    };
}

#[test]
fn the_reference_example_of_constants_gives_each_value() {
    let source = "let max_attempts = 3i;\nlet retry_delay = Duration.seconds(5i);\nlet madrid = TimeZone.from(\"Europe/Madrid\");\n";
    assert_eq!(only(source, "max_attempts"), Value::Int(3));
    assert_eq!(only(source, "retry_delay"), duration(|d| d.seconds = 5));
    assert_eq!(
        only(source, "madrid"),
        Value::Time(TimeValue::TimeZone("Europe/Madrid".to_string()))
    );
}

#[test]
fn every_evaluated_constant_has_a_type_and_a_failed_one_has_no_value() {
    let outcome = check_source("let good = 1i + 1i;\nlet bad = 9_223_372_036_854_775_807i + 1i;\n");
    let defs: Vec<_> = outcome
        .resolved
        .defs
        .iter()
        .filter(|def| def.kind == DefKind::Constant)
        .collect();
    assert_eq!(defs.len(), 2);
    for def in defs {
        assert!(outcome.typed.constant_types.contains_key(&def.id));
        assert_eq!(
            outcome.typed.constants.contains_key(&def.id),
            def.name == "good"
        );
    }
}

#[test]
fn logic_and_comparison_are_evaluated_with_short_circuit() {
    let source = "let a = not false and 1i < 2i;\nlet b = false and 1i < 2i;\nlet c = true or false;\nlet d = \"a\" < \"b\";\nlet e = Option.is_some(Option.Some { value: 1i });\nlet f = Option.is_none(Option.Some { value: 1i });\n";
    assert_eq!(only(source, "a"), Value::Bool(true));
    assert_eq!(only(source, "b"), Value::Bool(false));
    assert_eq!(only(source, "c"), Value::Bool(true));
    assert_eq!(only(source, "d"), Value::Bool(true));
    assert_eq!(only(source, "e"), Value::Bool(true));
    assert_eq!(only(source, "f"), Value::Bool(false));
}

#[test]
fn a_pipe_of_pure_prelude_calls_is_a_constant() {
    let source = "let words = String.split(\"b,a\", \",\")\n  |> Array.reverse(%)\n  |> String.join(%, \"+\");\n";
    assert_eq!(only(source, "words"), text("a+b"));
}
