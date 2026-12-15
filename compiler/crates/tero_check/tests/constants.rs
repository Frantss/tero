mod support;

use std::sync::Arc;

use tero_base::{CalendarDate, Decimal, DurationValue, TimeOfDay, TimeValue, Value};
use tero_resolve::DefKind;

use support::{Outcome, check_files, check_source};

const COMPILE_TIME: &str = "[bindings.constant.compile_time]";
const VALUE: &str = "[bindings.constant.value]";

fn value_in(outcome: &Outcome, name: &str) -> Option<Value> {
    let def = outcome
        .resolved
        .defs
        .iter()
        .find(|def| def.kind == DefKind::Constant && def.name == name)?;
    outcome.typed.constants.get(&def.id).cloned()
}

fn only(source: &str, name: &str) -> Value {
    let outcome = check_source(source);
    assert_eq!(
        outcome.rules(),
        Vec::<String>::new(),
        "{}",
        outcome.render()
    );
    value_in(&outcome, name).unwrap_or_else(|| panic!("no value for {name}"))
}

fn rejects(source: &str, expected: &[&str]) {
    let outcome = check_source(source);
    assert_eq!(outcome.rules(), expected, "{}", outcome.render());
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
    let source = "type Invoice = {\n  id: String,\n  amount: Decimal,\n};\nlet base = 100.0d;\nlet invoice = Invoice { id: \"a\", amount: base };\nlet total = Decimal.round(Decimal.sum([base, 21.0d]), 1i);\nlet ids = [\"a\", \"b\"];\nlet count = Array.length(ids);\n";
    assert_eq!(only(source, "total"), decimal(false, 1210, 1));
    assert_eq!(only(source, "count"), Value::Int(2));
    assert_eq!(
        only(source, "invoice"),
        Value::Record(vec![text("a"), decimal(false, 1000, 1)].into())
    );
}

#[test]
fn explicit_defect_during_constant_evaluation() {
    let source = r#"let bad = Never.unreachable("missing record");"#;
    let outcome = check_source(source);
    assert_eq!(outcome.rules(), [COMPILE_TIME], "{}", outcome.render());
    assert_eq!(
        outcome.diagnostics[0].span.start as usize,
        source.find("Never").unwrap()
    );
    assert!(
        outcome
            .render()
            .contains("[memory.defect.explicit]): missing record")
    );
    assert_eq!(
        only(
            r#"let ok = true or Never.unreachable("not evaluated");"#,
            "ok"
        ),
        Value::Bool(true)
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
        "let same = Array.map([1i, 2i], (item) => item);\n",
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
        only(
            "let total = Int.sum([base, 1i]);\nlet base = 41i;\n",
            "total"
        ),
        Value::Int(42)
    );
}

#[test]
fn a_failing_constant_is_reported_once_for_each_constant_that_uses_it() {
    rejects(
        "let bad = Int.sum([9_223_372_036_854_775_807i, 1i]);\nlet worse = Int.sum([bad, 1i]);\n",
        &[COMPILE_TIME],
    );
}

#[test]
fn int_overflow_in_a_pure_prelude_call_is_a_compile_error() {
    rejects(
        "let value = Int.sum([9_223_372_036_854_775_807i, 1i]);\n",
        &[COMPILE_TIME],
    );
}

#[test]
fn int_sum_checks_each_addition_left_to_right() {
    let source = "let total = Int.sum([9_223_372_036_854_775_807i, 1i, -1i]);\n";
    let outcome = check_source(source);
    assert_eq!(outcome.rules(), [COMPILE_TIME], "{}", outcome.render());
    assert!(outcome.render().contains("[prelude.int.defects]"));
    assert_eq!(
        outcome.diagnostics[0].span.start as usize,
        source.find("Int.sum").unwrap()
    );
    assert_eq!(
        only(
            "let total = Int.sum([9_223_372_036_854_775_807i, -1i, 1i]);\n",
            "total"
        ),
        Value::Int(i64::MAX)
    );
}

#[test]
fn int_remainder_has_the_sign_of_the_dividend() {
    let source = "let a = Int.remainder(7i, 2i);\nlet b = Int.abs(7i);\n";
    assert_eq!(only(source, "a"), Value::Int(1));
    assert_eq!(only(source, "b"), Value::Int(7));
}

#[test]
fn decimal_constants_keep_their_scale_and_compare_by_value() {
    let source = "let a = Decimal.sum([2.50d, 1.5d]);\nlet b = Decimal.compare(2.5d, 2.50d);\nlet c = Decimal.compare(2.5d, 2.51d);\nlet d = Decimal.abs(2.50d);\n";
    assert_eq!(only(source, "a"), decimal(false, 400, 2));
    assert_eq!(
        only(source, "b"),
        Value::Variant {
            index: 1,
            fields: vec![].into()
        }
    );
    assert_eq!(
        only(source, "c"),
        Value::Variant {
            index: 0,
            fields: vec![].into()
        }
    );
    assert_eq!(only(source, "d"), decimal(false, 250, 2));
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
            fields: vec![Value::Int(2)].into()
        }
    );
    assert_eq!(
        only(source, "e"),
        Value::Variant {
            index: 1,
            fields: vec![].into()
        }
    );
    assert_eq!(only(source, "f"), text("2"));
}

#[test]
fn decimal_text_and_parse_keep_the_scale() {
    let source = "let a = Decimal.to_string(2.50d);\nlet b = Decimal.parse(\"2.50\");\nlet c = Decimal.parse(\"2.5e3\");\nlet d = Int.to_decimal(7i);\nlet e = Decimal.sum([1.5d, 2.25d]);\nlet f = Decimal.sum(Array.empty());\n";
    assert_eq!(only(source, "a"), text("2.50"));
    assert_eq!(
        only(source, "b"),
        Value::Variant {
            index: 0,
            fields: vec![decimal(false, 250, 2)].into()
        }
    );
    assert_eq!(
        only(source, "c"),
        Value::Variant {
            index: 1,
            fields: vec![].into()
        }
    );
    assert_eq!(only(source, "d"), decimal(false, 7, 0));
    assert_eq!(only(source, "e"), decimal(false, 375, 2));
    assert_eq!(only(source, "f"), decimal(false, 0, 1));
}

#[test]
fn a_decimal_round_to_places_outside_the_range_is_a_compile_error() {
    rejects("let rounded = Decimal.round(1.5d, 29i);\n", &[COMPILE_TIME]);
}

#[test]
fn an_exact_decimal_result_needing_more_than_28_digits_is_a_compile_error_not_a_rounded_value() {
    rejects(
        "let sum = Decimal.sum([999_999_999_999_999_999_999_999_999.9d, 0.15d]);\n",
        &[COMPILE_TIME],
    );
    rejects(
        "let edge = Decimal.sum([99_999_999_999_999_999_999_999_999.99d, 0.01d]);\n",
        &[COMPILE_TIME],
    );
    assert_eq!(
        only(
            "let edge = Decimal.sum([9_999_999_999_999_999_999_999_999.99d, 0.01d]);\n",
            "edge"
        ),
        decimal(false, 1_000_000_000_000_000_000_000_000_000, 2)
    );
}

#[test]
fn a_prelude_call_prints_each_number_as_the_reference_says() {
    let source = "let count = Int.to_string(42i);\nlet price = Decimal.to_string(2.50d);\nlet ratio = Float.to_string(1.5f);\n";
    assert_eq!(only(source, "count"), text("42"));
    assert_eq!(only(source, "price"), text("2.50"));
    assert_eq!(only(source, "ratio"), text("1.5"));
}

#[test]
fn a_float_prints_the_shortest_text_where_the_form_is_not_in_question() {
    let source = "let small = Float.to_string(0.1f);\nlet again = Float.to_string(0.25f);\n";
    assert_eq!(only(source, "small"), text("0.1"));
    assert_eq!(only(source, "again"), text("0.25"));
}

#[test]
fn a_float_prints_plain_decimal_text_with_an_exponent_only_at_the_extremes() {
    let source = "let whole = Float.to_string(2.0f);\nlet hundred = Float.to_string(100.0f);\nlet thousand = Float.to_string(1_000.0f);\nlet small = Float.to_string(0.001f);\nlet tiny = Float.to_string(0.000000015f);\nlet zero = Float.to_string(0.0f);\nlet huge = Float.to_string(1_000_000_000_000_000_000_000.0f);\n";
    assert_eq!(only(source, "whole"), text("2.0"));
    assert_eq!(only(source, "hundred"), text("100.0"));
    assert_eq!(only(source, "thousand"), text("1000.0"));
    assert_eq!(only(source, "small"), text("0.001"));
    assert_eq!(only(source, "tiny"), text("1.5e-8"));
    assert_eq!(only(source, "zero"), text("0.0"));
    assert_eq!(only(source, "huge"), text("1.0e21"));
}

fn plain_literal(value: f64) -> String {
    let written = format!("{value}");
    let (whole, fraction) = written.split_once('.').unwrap_or((&written, "0"));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    format!("{grouped}.{fraction}f")
}

#[test]
fn a_constant_float_text_reads_back_through_float_parse() {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut values = vec![
        0.0,
        1.0,
        100.0,
        1000.0,
        0.001,
        0.5,
        123456789.0,
        0.1,
        5e-324,
        f64::MAX,
    ];
    for _ in 0..200 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let value = f64::from_bits(state);
        if value.is_finite() {
            values.push(value.abs());
        }
        values.push((state % 1_000_000) as f64 / 1_000.0);
    }
    let mut source = String::new();
    for (index, value) in values.iter().enumerate() {
        let literal = plain_literal(*value);
        source.push_str(&format!(
            "let back_{index} = Float.parse(Float.to_string({literal}));\n"
        ));
    }
    let outcome = check_source(&source);
    assert_eq!(
        outcome.rules(),
        Vec::<String>::new(),
        "{}",
        outcome.render()
    );
    for (index, expected) in values.iter().enumerate() {
        assert_eq!(
            value_in(&outcome, &format!("back_{index}")),
            Some(Value::Variant {
                index: 0,
                fields: Arc::new(vec![Value::Float(*expected)])
            }),
            "{}",
            plain_literal(*expected)
        );
    }
}

#[test]
fn float_functions_are_ieee_and_the_platform_dependent_ones_are_unsupported() {
    let source = "let root = Float.sqrt(16.0f);\nlet up = Float.round(2.5f);\nlet whole = Float.to_int(2.0f);\nlet part = Float.to_int(2.5f);\nlet order = Float.compare(0.0f, 0.0f);\nlet sign = Float.sign(3.5f);\n";
    assert_eq!(only(source, "root"), Value::Float(4.0));
    assert_eq!(only(source, "up"), Value::Float(3.0));
    assert_eq!(
        only(source, "whole"),
        Value::Variant {
            index: 0,
            fields: vec![Value::Int(2)].into()
        }
    );
    assert_eq!(
        only(source, "part"),
        Value::Variant {
            index: 1,
            fields: vec![].into()
        }
    );
    assert_eq!(
        only(source, "order"),
        Value::Variant {
            index: 1,
            fields: vec![].into()
        }
    );
    assert_eq!(only(source, "sign"), Value::Float(1.0));
    rejects(
        "let value = Float.exp(1.0f);\n",
        &["[bindings.constant.compile_time] unsupported"],
    );
}

#[test]
fn collections_keep_insertion_order_and_replace_in_place() {
    let source = "let map = #{ \"a\": 1i, \"b\": 2i };\nlet grown = Map.insert(map, \"a\", 9i);\nlet entries = Map.entries(grown);\nlet set = Set.insert(#[1i, 2i], 1i);\nlet size = Set.size(Set.insert(set, 3i));\nlet picked = Array.get([10i, 20i], 1i);\nlet outside = Array.get([10i, 20i], 5i);\nlet window = Array.slice([1i, 2i, 3i], 0i, 2i);\n";
    assert_eq!(
        only(source, "entries"),
        Value::Array(
            vec![
                Value::Record(vec![text("a"), Value::Int(9)].into()),
                Value::Record(vec![text("b"), Value::Int(2)].into()),
            ]
            .into()
        )
    );
    assert_eq!(
        only(source, "set"),
        Value::Set(vec![Value::Int(1), Value::Int(2)].into())
    );
    assert_eq!(only(source, "size"), Value::Int(3));
    assert_eq!(
        only(source, "picked"),
        Value::Variant {
            index: 0,
            fields: vec![Value::Int(20)].into()
        }
    );
    assert_eq!(
        only(source, "outside"),
        Value::Variant {
            index: 1,
            fields: vec![].into()
        }
    );
    assert_eq!(
        only(source, "window"),
        Value::Array(vec![Value::Int(1), Value::Int(2)].into())
    );
}

#[test]
fn string_functions_work_on_code_points() {
    let source = "let length = String.length(\"año\");\nlet parts = String.split(\"a,,b\", \",\");\nlet cut = String.slice(\"año\", 1i, 9i);\nlet joined = String.join([\"a\", \"b\"], \"-\");\nlet trimmed = String.trim(\"  x \");\nlet upper = String.to_upper(\"abc\");\nlet padded = String.replace(\"ab\", \"\", \"-\");\nlet repeated = String.repeat(\"ab\", 3i);\n";
    assert_eq!(only(source, "length"), Value::Int(3));
    assert_eq!(
        only(source, "parts"),
        Value::Array(vec![text("a"), text(""), text("b")].into())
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
fn equal_keys_in_a_computed_map_keep_the_first_position_and_the_last_value() {
    let map = "let first = \"a\";\nlet second = \"a\";\nlet other = \"b\";\nlet map = #{ first: 1i, other: 5i, second: 2i };\n";
    assert_eq!(
        only(map, "map"),
        Value::Map(
            vec![
                (Value::String("a".into()), Value::Int(2)),
                (Value::String("b".into()), Value::Int(5)),
            ]
            .into()
        )
    );
    let set = "let first = 1i;\nlet other = 2i;\nlet set = #[first, other, first];\n";
    assert_eq!(
        only(set, "set"),
        Value::Set(vec![Value::Int(1), Value::Int(2)].into())
    );
}

#[test]
fn arrays_compare_in_order_and_maps_and_sets_by_content() {
    let source = "let same_rows = Array.contains([#{1i: \"x\", 2i: \"y\"}], #{2i: \"y\", 1i: \"x\"});\nlet other_value = Array.contains([#{1i: \"x\"}], #{1i: \"y\"});\nlet same_order = Array.contains([[1i, 2i]], [2i, 1i]);\nlet same_items = Array.contains([#[1i, 2i, 3i]], #[3i, 1i, 2i]);\nlet fewer = Array.contains([#[1i]], #[1i, 2i]);\nlet nested = Array.contains([[#{1i: [#[2i, 3i]]}]], [#{1i: [#[3i, 2i]]}]);\nlet found = Array.contains([[1i]], [1i]);\n";
    for (name, expected) in [
        ("same_rows", true),
        ("other_value", false),
        ("same_order", false),
        ("same_items", true),
        ("fewer", false),
        ("nested", true),
        ("found", true),
    ] {
        assert_eq!(
            only(source, name),
            Value::Bool(expected),
            "{name} [expressions.comparison.collections]"
        );
    }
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
            fields: vec![Value::Int(3)].into()
        }
    );
    assert_eq!(only(source, "fallback"), Value::Int(8_080));
    assert_eq!(only(source, "parsed"), Value::Int(-12));
}

#[test]
fn a_brand_constant_holds_its_wrapped_value() {
    let source =
        "type Euros = brand Decimal;\nlet total = Euros { value: Decimal.sum([2.5d, 2.5d]) };\n";
    assert_eq!(only(source, "total"), decimal(false, 50, 1));
}

#[test]
fn a_record_spread_replaces_the_named_fields() {
    let source = "type Point = {\n  x: Int,\n  y: Int,\n};\nlet origin = Point { x: 1i, y: 2i };\nlet moved = Point { y: 5i, ...origin };\n";
    assert_eq!(
        only(source, "moved"),
        Value::Record(vec![Value::Int(1), Value::Int(5)].into())
    );
}

#[test]
fn durations_are_built_unbalanced_and_added_balanced() {
    let source = "let delay = Duration.seconds(5i);\nlet sum = Duration.add(Duration.hours(1i), Duration.minutes(30i));\nlet negative = Duration.negated(delay);\n";
    assert_eq!(only(source, "delay"), duration(|d| d.seconds = 5));
    assert_eq!(
        only(source, "sum"),
        duration(|d| {
            d.hours = 1;
            d.minutes = 30;
        })
    );
    assert_eq!(only(source, "negative"), duration(|d| d.seconds = -5));
}

#[test]
fn duration_comparison_is_by_length() {
    let source = "let hour = Duration.hours(1i);\nlet minutes = Duration.minutes(60i);\nlet same = Duration.compare(hour, minutes);\nlet shorter = Duration.compare(Duration.seconds(5i), hour);\n";
    assert_eq!(
        only(source, "same"),
        Value::Variant {
            index: 1,
            fields: vec![].into()
        }
    );
    assert_eq!(
        only(source, "shorter"),
        Value::Variant {
            index: 0,
            fields: vec![].into()
        }
    );
    rejects(
        "let order = Duration.compare(Duration.years(1i), Duration.days(1i));\n",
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
    let source = "let a = Time.add(@23:30, Duration.hours(1i));\nlet b = Time.until(@09:00, @17:30);\nlet c = DateTime.add(@2026-12-31T23:00, Duration.hours(2i));\nlet d = DateTime.until(@2026-12-14T09:00, @2026-12-16T08:00);\n";
    let clock = |hour, minute| TimeOfDay {
        hour,
        minute,
        second: 0,
        nanosecond: 0,
    };
    assert_eq!(
        only(source, "a"),
        Value::Time(TimeValue::Time(clock(0, 30)))
    );
    assert_eq!(
        only(source, "b"),
        duration(|d| {
            d.hours = 8;
            d.minutes = 30;
        })
    );
    assert_eq!(
        only(source, "c"),
        Value::Time(TimeValue::DateTime(
            CalendarDate {
                year: 2027,
                month: 1,
                day: 1
            },
            clock(1, 0)
        ))
    );
    assert_eq!(
        only(source, "d"),
        duration(|d| {
            d.days = 1;
            d.hours = 23;
        })
    );
}

#[test]
fn an_instant_takes_exact_time_only() {
    let source = "let later = Instant.add(@2026-12-14T08:00:00Z, Duration.hours(24i));\nlet gap = Instant.until(@2026-12-14T08:00:00Z, @2026-12-14T10:00:00Z);\n";
    assert_eq!(
        only(source, "later"),
        Value::Time(TimeValue::Instant {
            epoch_nanoseconds: 1797321600000000000
        })
    );
    assert_eq!(only(source, "gap"), duration(|d| d.seconds = 7200));
    rejects(
        "let later = Instant.add(@2026-12-14T08:00:00Z, Duration.days(1i));\n",
        &[COMPILE_TIME],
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
        ("app/other.tero", "let magnitude = Int.abs(attempts);\n"),
    ]);
    assert_eq!(
        outcome.rules(),
        Vec::<String>::new(),
        "{}",
        outcome.render()
    );
    assert_eq!(value_in(&outcome, "magnitude"), Some(Value::Int(3)));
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
    let outcome = check_source(
        "let good = Int.abs(1i);\nlet bad = Int.sum([9_223_372_036_854_775_807i, 1i]);\n",
    );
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
fn option_tests_are_evaluated_as_pure_prelude_calls() {
    let source = "let e = Option.is_some(Option.Some { value: 1i });\nlet f = Option.is_none(Option.Some { value: 1i });\n";
    assert_eq!(only(source, "e"), Value::Bool(true));
    assert_eq!(only(source, "f"), Value::Bool(false));
}

#[test]
fn a_pipe_of_pure_prelude_calls_is_a_constant() {
    let source = "let words = String.split(\"b,a\", \",\")\n  |> Array.reverse(%)\n  |> String.join(%, \"+\");\n";
    assert_eq!(only(source, "words"), text("a+b"));
}

#[test]
fn repeated_references_share_one_node_per_declaration() {
    for n in [35, 70] {
        let mut source = String::from("let r0 = [1i];\n");
        for i in 1..=n {
            let prev = i - 1;
            source.push_str(&format!("let r{i} = [r{prev},r{prev}];\n"));
        }
        tero_check::work_counters::take_constant_steps();
        let root = only(&source, &format!("r{n}"));
        let steps = tero_check::work_counters::take_constant_steps();
        assert_eq!(steps, 3 * n + 2, "[bindings.constant.compile_time]");
        let mut nodes = std::collections::HashSet::new();
        let mut work = vec![&root];
        let mut visits = 0;
        while let Some(value) = work.pop() {
            visits += 1;
            if let Some(id) = value.node_id()
                && nodes.insert(id)
            {
                work.extend(value.children());
            }
        }
        assert_eq!(nodes.len(), n + 1, "[bindings.constant.form]");
        assert_eq!(visits, 2 * n + 2, "[bindings.constant.form]");
        assert!(
            format!("{root:?}").len() < 64 * (n + 1),
            "[bindings.constant.form]"
        );
    }
}

#[test]
fn independently_built_doubling_keys_compare_by_value() {
    let mut source =
        String::from("type Tree = | Leaf { n: Int } | Pair { left: Tree, right: Tree };\n");
    for prefix in ["a", "b"] {
        source.push_str(&format!("let {prefix}0 = Tree.Leaf {{ n: 1i }};\n"));
        for i in 1..=70 {
            let prev = i - 1;
            source.push_str(&format!(
                "let {prefix}{i} = Tree.Pair {{ left: {prefix}{prev}, right: {prefix}{prev} }};\n"
            ));
        }
    }
    let map = format!("{source}let bad = #{{a70: 1i,b70: 2i}};\n");
    let value = only(&map, "bad");
    let Value::Map(entries) = &value else {
        panic!("a map");
    };
    assert_eq!(entries.len(), 1);
    let set = format!("{source}let bad = #[a70,b70];\n");
    let value = only(&set, "bad");
    let Value::Set(items) = &value else {
        panic!("a set");
    };
    assert_eq!(items.len(), 1);
}

#[test]
fn type_inference_follows_a_deep_forward_reference_chain_iteratively() {
    let mut source = String::from("type L = | Nil | Cons { tail: L };\n");
    for i in (1..=4096).rev() {
        let prev = i - 1;
        source.push_str(&format!("let n{i} = L.Cons {{ tail: n{prev} }};\n"));
    }
    source.push_str("let n0 = L.Nil;\n");
    let value = only(&source, "n4096");
    let mut cursor = &value;
    for _ in 0..4096 {
        let Value::Variant { index: 1, fields } = cursor else {
            panic!("[bindings.constant.form]")
        };
        cursor = &fields[0];
    }
    assert!(
        matches!(cursor, Value::Variant { index: 0, .. }),
        "[bindings.constant.form]"
    );
}

#[test]
fn a_float_inside_a_shared_compound_constant_keeps_its_value_and_its_text() {
    let source = "type Reading = {\n  ratio: Float,\n  samples: Array<Float>,\n};\n\nlet samples = [0.001f, 1_000.0f, 0.5f];\nlet reading = Reading { ratio: 2.0f, samples };\nlet copy = reading;\nlet first = Array.first(samples);\nlet shown = Float.to_string(0.001f);\nlet whole = Float.to_string(2.0f);\n";
    let array = Value::Array(Arc::new(vec![
        Value::Float(0.001),
        Value::Float(1000.0),
        Value::Float(0.5),
    ]));
    let record = Value::Record(Arc::new(vec![Value::Float(2.0), array.clone()]));
    assert_eq!(only(source, "reading"), record);
    assert_eq!(only(source, "copy"), record);
    assert_eq!(
        only(source, "first"),
        Value::Variant {
            index: 0,
            fields: Arc::new(vec![Value::Float(0.001)])
        }
    );
    assert_eq!(only(source, "shown"), text("0.001"));
    assert_eq!(only(source, "whole"), text("2.0"));
}

#[test]
fn a_constant_folds_unary_and_binary_arithmetic_with_the_run_time_results() {
    let source = "let low = -1i;\nlet seconds_per_hour = 60i * 60i;\nlet sum = 7i + 5i;\nlet gap = 7i - 12i;\nlet toward_zero = -7i / 2i;\nlet negative_divisor = 7i / -2i;\nlet both = -7i / -2i;\nlet ratio = 7.5f / 2.5f;\nlet product = 1.5f * 4.0f;\nlet exact = 1.25d + 2.5d;\nlet scaled = 2.50d * 2.0d;\nlet minus = -2.5d;\nlet chain = 1i + 2i * 3i;\n";
    assert_eq!(only(source, "low"), Value::Int(-1));
    assert_eq!(only(source, "seconds_per_hour"), Value::Int(3600));
    assert_eq!(only(source, "sum"), Value::Int(12));
    assert_eq!(only(source, "gap"), Value::Int(-5));
    assert_eq!(only(source, "toward_zero"), Value::Int(-3));
    assert_eq!(only(source, "negative_divisor"), Value::Int(-3));
    assert_eq!(only(source, "both"), Value::Int(3));
    assert_eq!(only(source, "ratio"), Value::Float(3.0));
    assert_eq!(only(source, "product"), Value::Float(6.0));
    assert_eq!(only(source, "exact"), decimal(false, 375, 2));
    assert_eq!(only(source, "scaled"), decimal(false, 5000, 3));
    assert_eq!(only(source, "minus"), decimal(true, 25, 1));
    assert_eq!(only(source, "chain"), Value::Int(7));
}

#[test]
fn a_constant_folds_comparison_and_logic_operators() {
    let source = "let less = 1i < 2i;\nlet text_order = \"a\" < \"b\";\nlet decimals = 2.5d == 2.50d;\nlet zeros = 0.0f == -0.0f;\nlet not_a_number = 0.0f / 1.0f != 0.0f / 1.0f;\nlet days = @2026-12-14 < @2026-12-15;\nlet arrays = [1i, 2i] == [1i, 2i];\nlet reordered = [1i, 2i] == [2i, 1i];\nlet sets = #[2i, 1i] == #[1i, 2i];\nlet maps = #{ \"a\": 1i, \"b\": 2i } == #{ \"b\": 2i, \"a\": 1i };\nlet both = true and not false;\nlet either = false or false;\nlet grouped = (1i < 2i) and (2i < 1i);\n";
    for (name, expected) in [
        ("less", true),
        ("text_order", true),
        ("decimals", true),
        ("zeros", true),
        ("not_a_number", false),
        ("days", true),
        ("arrays", true),
        ("reordered", false),
        ("sets", true),
        ("maps", true),
        ("both", true),
        ("either", false),
        ("grouped", false),
    ] {
        assert_eq!(only(source, name), Value::Bool(expected), "{name}");
    }
}

#[test]
fn a_constant_interpolates_every_printable_type_with_the_run_time_text() {
    let source = "type Meters = brand Int;\nlet count = 42i;\nlet ratio = 0.001f;\nlet whole = 1_000.0f;\nlet huge = 1_000_000_000_000_000_000_000.0f;\nlet price = 2.50d;\nlet flag = true;\nlet name = \"Ada\";\nlet length = Meters { value: 5i };\nlet day = @2026-12-14;\nlet span = Duration.hours(2i);\nlet greeting = \"Hello, {name}\";\nlet line = \"{count} {ratio} {whole} {huge} {price} {flag} {name} {day} {span}\";\nlet shown = \"{length}\";\n";
    assert_eq!(only(source, "greeting"), text("Hello, Ada"));
    assert_eq!(
        only(source, "line"),
        text("42 0.001 1000.0 1.0e21 2.50 true Ada 2026-12-14 PT2H")
    );
    assert_eq!(only(source, "shown"), text("5"));
}

#[test]
fn a_constant_value_that_would_stop_at_run_time_is_a_compile_error_at_the_operator() {
    for (source, rule, start) in [
        (
            "let bad = 9_223_372_036_854_775_807i + 1i;\n",
            "memory.defect.overflow",
            10,
        ),
        (
            "let bad = -9_223_372_036_854_775_807i - 2i;\n",
            "memory.defect.overflow",
            10,
        ),
        (
            "let bad = 4_611_686_018_427_387_904i * 2i;\n",
            "memory.defect.overflow",
            10,
        ),
        (
            "let low = -9_223_372_036_854_775_807i - 1i;\nlet bad = low / -1i;\n",
            "memory.defect.overflow",
            54,
        ),
        (
            "let low = -9_223_372_036_854_775_807i - 1i;\nlet bad = -low;\n",
            "memory.defect.overflow",
            54,
        ),
        (
            "let bad = 99_999_999_999_999_999_999_999_999.9d * 10.0d;\n",
            "types.decimal.precision",
            10,
        ),
    ] {
        let outcome = check_source(source);
        assert_eq!(
            outcome.rules(),
            [COMPILE_TIME],
            "{source}\n{}",
            outcome.render()
        );
        let diagnostic = &outcome.diagnostics[0];
        assert!(
            diagnostic.message.contains(rule),
            "{source}: {}",
            diagnostic.message
        );
        assert_eq!(diagnostic.span.start, start, "{source}");
    }
}

#[test]
fn a_constant_operand_that_is_not_a_constant_still_breaks_the_value_rule() {
    rejects(
        "fn base() -> Int {\n  return 1i;\n}\nlet bad = base() + 1i;\n",
        &[VALUE],
    );
}

fn constant_chain(size: usize) -> String {
    let mut source = String::from("let c0 = 1i;\n");
    for index in 1..=size {
        source.push_str(&format!(
            "let c{index} = c{} + 1i;\nlet t{index} = \"{{c{index}}}\";\n",
            index - 1
        ));
    }
    source
}

#[test]
fn a_chain_of_constants_with_operators_takes_work_that_grows_with_its_length() {
    let mut steps = Vec::new();
    for size in [1_000usize, 10_000] {
        let source = constant_chain(size);
        tero_check::work_counters::take_constant_steps();
        assert_eq!(
            only(&source, &format!("c{size}")),
            Value::Int(size as i64 + 1)
        );
        steps.push(tero_check::work_counters::take_constant_steps());
    }
    assert_eq!(
        steps,
        [4 * 1_000 + 1, 4 * 10_000 + 1],
        "[bindings.constant.compile_time]"
    );
}

#[test]
fn a_decimal_division_rounds_to_28_digits_or_28_decimal_places_and_a_longer_literal_is_refused() {
    let source = "let small = 1.0d / 3_000.0d;\nlet third = 1.0d / 3.0d;\n";
    assert_eq!(
        only(source, "small"),
        decimal(false, 3_333_333_333_333_333_333_333_333, 28)
    );
    assert_eq!(
        only(source, "third"),
        decimal(false, 3_333_333_333_333_333_333_333_333_333, 28)
    );
    let outcome = check_source("let tiny = 0.00000000000000000000000000001d;\n");
    assert_eq!(
        outcome.rules(),
        ["[types.decimal.precision]"],
        "{}",
        outcome.render()
    );
    let exact =
        check_source("let tiny = 0.0000000000000000000000000001d;\nlet smaller = tiny * 0.5d;\n");
    assert_eq!(exact.rules(), [COMPILE_TIME], "{}", exact.render());
}
