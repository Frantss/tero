mod support;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;

use support::*;
use tero_base::{Decimal, Value, decimal, text};

const INT_FUNCTIONS: &str = "
fn max() -> Int {
  return 9_223_372_036_854_775_807i;
}

fn min() -> Int {
  return -9_223_372_036_854_775_807i - 1i;
}

fn add(a: Int, b: Int) -> Int {
  return a + b;
}

fn subtract(a: Int, b: Int) -> Int {
  return a - b;
}

fn multiply(a: Int, b: Int) -> Int {
  return a * b;
}

fn negate(a: Int) -> Int {
  return -a;
}

fn half(a: Int) -> Int {
  return a / 2i;
}

fn over_seven(a: Int) -> Int {
  return a / 7i;
}
";

fn main_source(functions: &str, body: &str) -> String {
    format!(
        "from \"@tero/host\" import {{ Console, native_console }};\n\n{functions}\nfn main() -> ExitCode {{\n  with native_console();\n{body}  return ExitCode.Success;\n}}\n"
    )
}

fn project_of(source: &str) -> tero_base::VirtualProject {
    let mut project = program("hello");
    project.insert("app/main.tero", source);
    project
}

static JAVASCRIPT: Mutex<()> = Mutex::new(());

fn run_source(source: &str) -> Run {
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    let name = format!("numbers-{:016x}", hasher.finish());
    let bytes = compile_valid(&project_of(source));
    let _one_at_a_time = JAVASCRIPT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    run_everywhere(&name, &bytes)
}

fn run(functions: &str, body: &str) -> Run {
    run_source(&main_of(functions, body))
}

fn main_of(functions: &str, body: &str) -> String {
    main_source(functions, body)
}

fn printed(lines: &[(&str, &str)]) -> (String, String) {
    let mut body = String::new();
    let mut expected = String::new();
    for (index, (expression, shown)) in lines.iter().enumerate() {
        body.push_str(&format!(
            "  let r{index} = {expression};\n  Console.print(\"{{r{index}}}\");\n"
        ));
        expected.push_str(shown);
        expected.push('\n');
    }
    (body, expected)
}

fn assert_prints(functions: &str, lines: &[(&str, &str)]) {
    let (body, expected) = printed(lines);
    let run = run(functions, &body);
    assert_eq!(run.stdout, expected);
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

fn position_of(source: &str, needle: &str) -> (usize, usize) {
    let offset = source
        .find(needle)
        .unwrap_or_else(|| panic!("{needle:?} is not in the program"));
    let line = source[..offset].matches('\n').count() + 1;
    let column = source[..offset]
        .rsplit('\n')
        .next()
        .unwrap()
        .chars()
        .count()
        + 1;
    (line, column)
}

fn defect_line(rule: &str, line: usize, column: usize) -> String {
    format!(
        r#"{{"event":"defect","end":{{"kind":"defect","defect":{{"rule":"{rule}","site":{{"path":"app/main.tero","line":{line},"column":{column}}}}}}}}}"#
    )
}

fn assert_defect_at(functions: &str, body: &str, rule: &str, needle: &str) {
    let source = main_of(functions, body);
    let (line, column) = position_of(&source, needle);
    let run = run_source(&source);
    assert_eq!(run.end, defect_line(rule, line, column), "{body}");
}

#[test]
fn checked_int_arithmetic_gives_exact_results_up_to_the_limits() {
    assert_prints(
        INT_FUNCTIONS,
        &[
            ("add(2i, 3i)", "5"),
            ("add(-7i, 3i)", "-4"),
            ("add(max(), 0i)", "9223372036854775807"),
            ("add(max(), min())", "-1"),
            ("add(min(), max())", "-1"),
            ("subtract(2i, 3i)", "-1"),
            ("subtract(0i, max())", "-9223372036854775807"),
            ("subtract(min(), 0i)", "-9223372036854775808"),
            ("subtract(-1i, min())", "9223372036854775807"),
            ("subtract(max(), max())", "0"),
            ("multiply(6i, 7i)", "42"),
            ("multiply(-6i, 7i)", "-42"),
            (
                "multiply(3_037_000_499i, 3_037_000_499i)",
                "9223372030926249001",
            ),
            ("multiply(max(), 1i)", "9223372036854775807"),
            ("multiply(min(), 1i)", "-9223372036854775808"),
            ("multiply(1i, min())", "-9223372036854775808"),
            ("multiply(0i, min())", "0"),
            ("multiply(min(), 0i)", "0"),
            ("multiply(-1i, max())", "-9223372036854775807"),
            (
                "multiply(4_294_967_296i, -2_147_483_648i)",
                "-9223372036854775808",
            ),
            ("half(7i)", "3"),
            ("half(-7i)", "-3"),
            ("over_seven(-50i)", "-7"),
            ("half(min())", "-4611686018427387904"),
            ("negate(5i)", "-5"),
            ("negate(-5i)", "5"),
            ("negate(0i)", "0"),
            ("negate(max())", "-9223372036854775807"),
        ],
    );
}

#[test]
fn int_overflow_at_each_operator_is_the_defect_with_the_operator_position() {
    let overflow = "memory.defect.overflow";
    let cases = [
        ("add(max(), 1i)", "a + b"),
        ("add(min(), -1i)", "a + b"),
        ("subtract(min(), 1i)", "a - b"),
        ("subtract(max(), -1i)", "a - b"),
        ("subtract(0i, min())", "a - b"),
        ("multiply(max(), 2i)", "a * b"),
        ("multiply(min(), -1i)", "a * b"),
        ("multiply(-1i, min())", "a * b"),
        ("multiply(4_294_967_296i, 4_294_967_296i)", "a * b"),
        ("multiply(3_037_000_500i, 3_037_000_500i)", "a * b"),
        ("multiply(-4_294_967_296i, 2_147_483_649i)", "a * b"),
    ];
    for (expression, operator) in cases {
        let body = format!("  let r = {expression};\n  Console.print(\"{{r}}\");\n");
        assert_defect_at(INT_FUNCTIONS, &body, overflow, operator);
    }
}

#[test]
fn negating_the_smallest_int_is_its_own_defect() {
    assert_defect_at(
        INT_FUNCTIONS,
        "  let r = negate(min());\n  Console.print(\"{r}\");\n",
        "expressions.arithmetic.negate_overflow",
        "-a",
    );
}

#[test]
fn a_defect_stops_the_program_before_any_later_output() {
    let body =
        "  Console.print(\"before\");\n  let r = add(max(), 1i);\n  Console.print(\"{r}\");\n";
    let run = run(INT_FUNCTIONS, body);
    assert_eq!(run.stdout, "before\n");
    assert!(run.end.contains("memory.defect.overflow"), "{}", run.end);
}

const FLOAT_FUNCTIONS: &str = "
fn add(a: Float, b: Float) -> Float {
  return a + b;
}

fn subtract(a: Float, b: Float) -> Float {
  return a - b;
}

fn multiply(a: Float, b: Float) -> Float {
  return a * b;
}

fn quarter(a: Float) -> Float {
  return a / 4.0f;
}

fn negate(a: Float) -> Float {
  return -a;
}

fn less(a: Float, b: Float) -> Bool {
  return a < b;
}

fn less_equal(a: Float, b: Float) -> Bool {
  return a <= b;
}

fn greater(a: Float, b: Float) -> Bool {
  return a > b;
}

fn greater_equal(a: Float, b: Float) -> Bool {
  return a >= b;
}

fn same(a: Float, b: Float) -> Bool {
  return a == b;
}

fn differs(a: Float, b: Float) -> Bool {
  return a != b;
}

fn nan() -> Float {
  return Float.sqrt(-1.0f);
}

fn infinity() -> Float {
  return Float.power(10.0f, 400.0f);
}

fn zero() -> Float {
  return 0.0f;
}
";

#[test]
fn float_arithmetic_is_ieee_and_prints_the_shortest_text() {
    assert_prints(
        FLOAT_FUNCTIONS,
        &[
            ("add(1.5f, 2.25f)", "3.75"),
            ("add(0.1f, 0.2f)", "0.30000000000000004"),
            ("subtract(0.5f, 1.75f)", "-1.25"),
            ("multiply(1.5f, 1.5f)", "2.25"),
            ("quarter(1.0f)", "0.25"),
            ("negate(2.5f)", "-2.5"),
            ("negate(-0.125f)", "0.125"),
            ("multiply(0.5f, 0.0078125f)", "0.00390625"),
        ],
    );
}

#[test]
fn float_comparison_follows_ieee_with_nan_and_signed_zero() {
    assert_prints(
        FLOAT_FUNCTIONS,
        &[
            ("less(1.5f, 2.5f)", "true"),
            ("less(2.5f, 1.5f)", "false"),
            ("less_equal(2.5f, 2.5f)", "true"),
            ("greater(2.5f, 1.5f)", "true"),
            ("greater_equal(1.5f, 2.5f)", "false"),
            ("same(0.5f, 0.5f)", "true"),
            ("same(zero(), negate(zero()))", "true"),
            ("differs(zero(), negate(zero()))", "false"),
            ("same(nan(), nan())", "false"),
            ("differs(nan(), nan())", "true"),
            ("less(nan(), 1.5f)", "false"),
            ("less_equal(nan(), nan())", "false"),
            ("greater(1.5f, nan())", "false"),
            ("greater_equal(nan(), nan())", "false"),
            ("same(infinity(), infinity())", "true"),
            ("greater(infinity(), 1.5f)", "true"),
            ("less(negate(infinity()), 1.5f)", "true"),
        ],
    );
}

#[test]
fn float_overflow_is_infinity_and_not_a_defect() {
    assert_prints(
        FLOAT_FUNCTIONS,
        &[
            ("greater(multiply(infinity(), 2.0f), 1.5f)", "true"),
            ("same(multiply(infinity(), 2.0f), infinity())", "true"),
            (
                "same(subtract(infinity(), infinity()), subtract(infinity(), infinity()))",
                "false",
            ),
        ],
    );
}

#[test]
fn the_text_of_nan_and_the_infinities_stops_with_the_text_rule() {
    let rule = "lexical.interpolation.text";
    let cases = ["nan()", "infinity()", "negate(infinity())"];
    for value in cases {
        let body = format!("  let value = {value};\n  Console.print(\"{{value}}\");\n");
        let source = main_of(FLOAT_FUNCTIONS, &body);
        let (line, _) = position_of(&source, "Console.print");
        let run = run_source(&source);
        let prefix = format!(
            r#"{{"event":"defect","end":{{"kind":"defect","defect":{{"rule":"{rule}","site":{{"path":"app/main.tero","line":"#
        );
        assert!(run.end.starts_with(&prefix), "{value}: {}", run.end);
        let _ = line;
        assert_eq!(run.stdout, "", "{value}");
    }
}

const FLOAT_TEXT_FUNCTIONS: &str = "
fn text_of(a: Float) -> String {
  return Float.to_string(a);
}

fn reads_back(a: Float) -> Bool {
  return match Float.parse(Float.to_string(a)) {
    Option.Some { value } => value == a,
    Option.None => false,
  };
}
";

#[test]
fn float_text_is_plain_decimal_and_float_parse_reads_it_back() {
    let functions = format!("{FLOAT_FUNCTIONS}{FLOAT_TEXT_FUNCTIONS}");
    assert_prints(
        &functions,
        &[
            ("text_of(3.0f)", "3.0"),
            ("text_of(zero())", "0.0"),
            ("text_of(negate(zero()))", "-0.0"),
            ("text_of(100.0f)", "100.0"),
            ("text_of(1_000.0f)", "1000.0"),
            ("text_of(0.001f)", "0.001"),
            ("text_of(0.01f)", "0.01"),
            ("text_of(1.5f)", "1.5"),
            ("text_of(multiply(1.5f, 1_000_000.0f))", "1500000.0"),
            ("text_of(negate(0.5f))", "-0.5"),
            ("text_of(0.000000000000000000000000000000001f)", "1.0e-33"),
            ("text_of(0.0000001f)", "1.0e-7"),
            ("text_of(0.000001f)", "0.000001"),
            (
                "text_of(100_000_000_000_000_000_000.0f)",
                "100000000000000000000.0",
            ),
            ("text_of(1_000_000_000_000_000_000_000.0f)", "1.0e21"),
            ("text_of(0.00000000015f)", "1.5e-10"),
        ],
    );
}

#[test]
fn float_text_reads_back_as_the_same_value_at_run_time() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut values = vec![
        f64::MAX,
        f64::MIN,
        f64::MIN_POSITIVE,
        f64::from_bits(1),
        f64::from_bits(0x000F_FFFF_FFFF_FFFF),
        f64::EPSILON,
        9_007_199_254_740_993.0,
        1e21,
        1e22,
        0.1 + 0.2,
    ];
    for exponent in (-320..=300).step_by(20) {
        values.push(1.5 * 10f64.powi(exponent));
    }
    while values.len() < 120 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let value = f64::from_bits(state);
        if value.is_finite() {
            values.push(value);
        }
    }
    let mut body = String::new();
    let mut expected = String::new();
    for (index, value) in values.iter().enumerate() {
        let literal = float_literal(*value);
        body.push_str(&format!(
            "  let ok{index} = reads_back({literal});\n  Console.print(\"{{ok{index}}}\");\n  let text{index} = text_of({literal});\n  Console.print(text{index});\n"
        ));
        expected.push_str(&format!(
            "true\n{}\n",
            text::float_text(*value).expect("finite").as_str()
        ));
    }
    let run = run(&format!("{FLOAT_FUNCTIONS}{FLOAT_TEXT_FUNCTIONS}"), &body);
    assert_eq!(run.stdout, expected);
    assert_eq!(run.end, exit_line(0));
}

const FLOAT_LIBRARY: &str = "
fn int_value(a: Int) -> Float {
  return Int.to_float(a);
}

fn root(a: Float) -> Float {
  return Float.sqrt(a);
}

fn power(a: Float, b: Float) -> Float {
  return Float.power(a, b);
}

fn exp(a: Float) -> Float {
  return Float.exp(a);
}

fn ln(a: Float) -> Float {
  return Float.ln(a);
}

fn round(a: Float) -> Float {
  return Float.round(a);
}

fn floor(a: Float) -> Float {
  return Float.floor(a);
}

fn ceil(a: Float) -> Float {
  return Float.ceil(a);
}

fn truncate(a: Float) -> Float {
  return Float.truncate(a);
}

fn absolute(a: Float) -> Float {
  return Float.abs(a);
}

fn sign(a: Float) -> Float {
  return Float.sign(a);
}

fn smaller(a: Float, b: Float) -> Float {
  return Float.min(a, b);
}

fn larger(a: Float, b: Float) -> Float {
  return Float.max(a, b);
}

fn before(a: Float, b: Float) -> Bool {
  return Float.compare(a, b) == Ordering.Less;
}

fn level(a: Float, b: Float) -> Bool {
  return Float.compare(a, b) == Ordering.Equal;
}

fn after(a: Float, b: Float) -> Bool {
  return Float.compare(a, b) == Ordering.Greater;
}

fn same(a: Float, b: Float) -> Bool {
  return a == b;
}

fn less(a: Float, b: Float) -> Bool {
  return a < b;
}

fn nan() -> Float {
  return Float.sqrt(-1.0f);
}

fn zero() -> Float {
  return 0.0f;
}

fn negate(a: Float) -> Float {
  return -a;
}
";

#[test]
fn the_float_functions_of_the_core_tier_give_the_reference_results() {
    assert_prints(
        FLOAT_LIBRARY,
        &[
            ("root(2.25f)", "1.5"),
            ("power(2.0f, 0.5f)", "1.4142135623730951"),
            ("power(2.0f, -1.0f)", "0.5"),
            ("same(exp(1.0f), 2.7182818284590455f)", "true"),
            ("same(exp(0.0f), 1.0f)", "true"),
            ("less(2.71828f, exp(1.0f))", "true"),
            ("less(exp(1.0f), 2.71829f)", "true"),
            ("same(ln(1.0f), zero())", "true"),
            ("same(ln(0.0f), negate(power(10.0f, 400.0f)))", "true"),
            ("same(nan(), ln(negate(1.0f)))", "false"),
            ("same(round(2.5f), 3.0f)", "true"),
            ("same(round(negate(2.5f)), negate(3.0f))", "true"),
            ("same(round(0.49999999999999994f), 0.0f)", "true"),
            ("same(floor(2.7f), 2.0f)", "true"),
            ("same(floor(negate(2.2f)), negate(3.0f))", "true"),
            ("same(ceil(2.2f), 3.0f)", "true"),
            ("same(truncate(negate(2.7f)), negate(2.0f))", "true"),
            ("absolute(negate(2.5f))", "2.5"),
            ("same(sign(negate(7.5f)), negate(1.0f))", "true"),
            ("same(sign(0.25f), 1.0f)", "true"),
            ("same(sign(zero()), zero())", "true"),
            ("same(sign(negate(zero())), negate(zero()))", "true"),
            ("same(sign(nan()), sign(nan()))", "false"),
            ("smaller(1.5f, 2.5f)", "1.5"),
            ("larger(1.5f, 2.5f)", "2.5"),
            ("same(smaller(nan(), 1.5f), 1.5f)", "false"),
            ("same(larger(1.5f, nan()), 1.5f)", "false"),
            ("before(negate(zero()), zero())", "true"),
            ("level(zero(), zero())", "true"),
            ("after(nan(), power(10.0f, 400.0f))", "true"),
            ("level(nan(), nan())", "true"),
            ("before(1.5f, nan())", "true"),
            ("before(2.5f, 1.5f)", "false"),
            ("after(2.5f, 1.5f)", "true"),
            ("same(int_value(3i), 3.0f)", "true"),
        ],
    );
}

const DECIMAL_FUNCTIONS: &str = "
fn add(a: Decimal, b: Decimal) -> Decimal {
  return a + b;
}

fn subtract(a: Decimal, b: Decimal) -> Decimal {
  return a - b;
}

fn multiply(a: Decimal, b: Decimal) -> Decimal {
  return a * b;
}

fn third(a: Decimal) -> Decimal {
  return a / 3.0d;
}

fn quarter(a: Decimal) -> Decimal {
  return a / 4.0d;
}

fn negate(a: Decimal) -> Decimal {
  return -a;
}

fn same(a: Decimal, b: Decimal) -> Bool {
  return a == b;
}

fn differs(a: Decimal, b: Decimal) -> Bool {
  return a != b;
}

fn less(a: Decimal, b: Decimal) -> Bool {
  return a < b;
}

fn less_equal(a: Decimal, b: Decimal) -> Bool {
  return a <= b;
}

fn greater(a: Decimal, b: Decimal) -> Bool {
  return a > b;
}

fn greater_equal(a: Decimal, b: Decimal) -> Bool {
  return a >= b;
}

fn round(a: Decimal, places: Int) -> Decimal {
  return Decimal.round(a, places);
}

fn floor(a: Decimal) -> Decimal {
  return Decimal.floor(a);
}

fn ceil(a: Decimal) -> Decimal {
  return Decimal.ceil(a);
}

fn truncate(a: Decimal) -> Decimal {
  return Decimal.truncate(a);
}

fn from_int(a: Int) -> Decimal {
  return Int.to_decimal(a);
}

fn text(a: Decimal) -> String {
  return Decimal.to_string(a);
}

fn max() -> Int {
  return 9_223_372_036_854_775_807i;
}

fn min() -> Int {
  return -9_223_372_036_854_775_807i - 1i;
}
";

#[test]
fn decimal_arithmetic_is_exact_and_keeps_the_scale() {
    assert_prints(
        DECIMAL_FUNCTIONS,
        &[
            ("add(1.10d, 2.205d)", "3.305"),
            ("add(0.1d, 0.2d)", "0.3"),
            ("subtract(1.00d, 2.5d)", "-1.50"),
            ("multiply(2.50d, 1.2d)", "3.000"),
            ("multiply(-1.5d, 2.0d)", "-3.00"),
            ("third(1.0d)", "0.3333333333333333333333333333"),
            ("third(2.0d)", "0.6666666666666666666666666667"),
            ("quarter(10.0d)", "2.5"),
            ("negate(2.50d)", "-2.50"),
            ("negate(-1.5d)", "1.5"),
            ("negate(0.00d)", "0.00"),
            (
                "add(999_999_999_999_999_999_999_999_999.9d, 0.0d)",
                "999999999999999999999999999.9",
            ),
        ],
    );
}

#[test]
fn decimal_comparison_is_by_value_and_not_by_scale() {
    assert_prints(
        DECIMAL_FUNCTIONS,
        &[
            ("same(1.0d, 1.00d)", "true"),
            ("same(1.0d, 1.01d)", "false"),
            ("differs(2.5d, 2.50d)", "false"),
            ("differs(2.5d, 2.51d)", "true"),
            ("less(1.0d, 1.5d)", "true"),
            ("less(1.5d, 1.5d)", "false"),
            ("less_equal(1.5d, 1.50d)", "true"),
            ("greater(-1.0d, -1.5d)", "true"),
            ("greater_equal(-1.5d, -1.0d)", "false"),
            ("less(-1.0d, 1.0d)", "true"),
            ("same(0.0d, negate(0.0d))", "true"),
            ("less(negate(0.0d), 0.0d)", "false"),
        ],
    );
}

#[test]
fn the_decimal_functions_of_the_core_tier_give_the_reference_results() {
    assert_prints(
        DECIMAL_FUNCTIONS,
        &[
            ("round(2.345d, 2i)", "2.34"),
            ("round(2.355d, 2i)", "2.36"),
            ("round(2.5d, 2i)", "2.50"),
            ("round(-2.345d, 2i)", "-2.34"),
            ("round(2.5d, 0i)", "2"),
            ("round(3.5d, 0i)", "4"),
            ("floor(2.7d)", "2"),
            ("floor(-2.5d)", "-3"),
            ("ceil(2.1d)", "3"),
            ("ceil(-2.1d)", "-2"),
            ("truncate(-2.9d)", "-2"),
            ("from_int(-42i)", "-42"),
            ("from_int(0i)", "0"),
            ("from_int(max())", "9223372036854775807"),
            ("from_int(min())", "-9223372036854775808"),
            ("text(2.50d)", "2.50"),
            ("text(negate(0.00d))", "0.00"),
        ],
    );
}

#[test]
fn a_decimal_result_too_large_is_the_precision_defect_at_the_operator() {
    let rule = "types.decimal.precision";
    let cases = [
        (
            "multiply(999_999_999_999_999_999_999_999_999.9d, 100.0d)",
            "a * b",
        ),
        (
            "multiply(-999_999_999_999_999_999_999_999_999.9d, 100.0d)",
            "a * b",
        ),
        (
            "multiply(1_000_000_000_000_000.0d, 1_000_000_000_000_000_000.0d)",
            "a * b",
        ),
    ];
    for (expression, operator) in cases {
        let body = format!("  let r = {expression};\n  Console.print(\"{{r}}\");\n");
        assert_defect_at(DECIMAL_FUNCTIONS, &body, rule, operator);
    }
}

#[test]
fn an_exact_result_needing_more_than_28_digits_is_the_precision_defect_not_a_rounded_value() {
    let rule = "types.decimal.precision";
    let cases = [
        (
            "add(999_999_999_999_999_999_999_999_999.9d, 0.15d)",
            "a + b",
        ),
        (
            "add(99_999_999_999_999_999_999_999_999.99d, 0.01d)",
            "a + b",
        ),
        (
            "subtract(999_999_999_999_999_999_999_999_999.9d, 0.15d)",
            "a - b",
        ),
        (
            "multiply(1.000000000000000000000000001d, 1.000000000000000000000000001d)",
            "a * b",
        ),
    ];
    for (expression, operator) in cases {
        let body = format!("  let r = {expression};\n  Console.print(\"{{r}}\");\n");
        assert_defect_at(DECIMAL_FUNCTIONS, &body, rule, operator);
    }
}

#[test]
fn rounding_to_places_outside_zero_to_twenty_eight_is_its_defect() {
    for places in ["29i", "-1i"] {
        let body = format!("  let r = round(1.5d, {places});\n  Console.print(\"{{r}}\");\n");
        assert_defect_at(
            DECIMAL_FUNCTIONS,
            &body,
            "prelude.decimal.round",
            "Decimal.round(a, places)",
        );
    }
}

const INT_LIBRARY: &str = "
fn max() -> Int {
  return 9_223_372_036_854_775_807i;
}

fn min() -> Int {
  return -9_223_372_036_854_775_807i - 1i;
}

fn absolute(a: Int) -> Int {
  return Int.abs(a);
}

fn remainder_two(a: Int) -> Int {
  return Int.remainder(a, 2i);
}

fn remainder_seven(a: Int) -> Int {
  return Int.remainder(a, 7i);
}

fn text(a: Int) -> String {
  return Int.to_string(a);
}

fn float_text(a: Float) -> String {
  return Float.to_string(a);
}

fn to_float(a: Int) -> Float {
  return Int.to_float(a);
}

fn same(a: Float, b: Float) -> Bool {
  return a == b;
}
";

#[test]
fn the_int_functions_of_the_core_tier_give_the_reference_results() {
    assert_prints(
        INT_LIBRARY,
        &[
            ("absolute(-5i)", "5"),
            ("absolute(5i)", "5"),
            ("absolute(0i)", "0"),
            ("absolute(max())", "9223372036854775807"),
            ("absolute(-max())", "9223372036854775807"),
            ("remainder_two(-7i)", "-1"),
            ("remainder_two(7i)", "1"),
            ("remainder_seven(-50i)", "-1"),
            ("remainder_seven(min())", "-1"),
            ("remainder_seven(14i)", "0"),
            ("text(min())", "-9223372036854775808"),
            ("text(0i)", "0"),
            ("float_text(2.75f)", "2.75"),
            ("same(to_float(3i), 3.0f)", "true"),
            (
                "same(to_float(max()), 9_223_372_036_854_775_808.0f)",
                "true",
            ),
            (
                "same(to_float(-9_007_199_254_740_993i), -9_007_199_254_740_992.0f)",
                "true",
            ),
        ],
    );
}

#[test]
fn int_abs_of_the_smallest_int_is_the_int_defect_at_the_call() {
    assert_defect_at(
        INT_LIBRARY,
        "  let r = absolute(min());\n  Console.print(\"{r}\");\n",
        "prelude.int.defects",
        "Int.abs(a)",
    );
}

#[test]
fn float_to_string_of_a_whole_number_keeps_the_point_and_of_nan_stops_with_the_text_rule() {
    assert_prints(INT_LIBRARY, &[("float_text(3.0f)", "3.0")]);
    assert_defect_at(
        &format!("{INT_LIBRARY}\nfn not_a_number() -> Float {{\n  return Float.sqrt(-1.0f);\n}}\n"),
        "  let r = float_text(not_a_number());\n  Console.print(r);\n",
        "lexical.interpolation.text",
        "Float.to_string(a)",
    );
}

const OPTION_FUNCTIONS: &str = "
fn show_int(parsed: Option<Int>) -> String {
  return match parsed {
    Option.Some { value } => \"some {value}\",
    Option.None => \"none\",
  };
}

fn show_float(parsed: Option<Float>) -> String {
  return match parsed {
    Option.Some { value } => \"some {value}\",
    Option.None => \"none\",
  };
}

fn show_decimal(parsed: Option<Decimal>) -> String {
  return match parsed {
    Option.Some { value } => \"some {value}\",
    Option.None => \"none\",
  };
}

fn say_int(number: Int) -> String {
  return \"some {number}\";
}

fn say_float(number: Float) -> String {
  return \"some {number}\";
}

fn say_decimal(number: Decimal) -> String {
  return \"some {number}\";
}

fn show_non_zero_int(checked: Option<NonZero<Int>>) -> String {
  return match checked {
    Option.Some { value } => say_int(NonZero.value(value)),
    Option.None => \"none\",
  };
}

fn show_non_zero_float(checked: Option<NonZero<Float>>) -> String {
  return match checked {
    Option.Some { value } => say_float(NonZero.value(value)),
    Option.None => \"none\",
  };
}

fn show_non_zero_decimal(checked: Option<NonZero<Decimal>>) -> String {
  return match checked {
    Option.Some { value } => say_decimal(NonZero.value(value)),
    Option.None => \"none\",
  };
}

fn nan() -> Float {
  return Float.sqrt(-1.0f);
}

fn zero() -> Float {
  return 0.0f;
}

fn infinity() -> Float {
  return Float.power(10.0f, 400.0f);
}

fn negate(a: Float) -> Float {
  return -a;
}
";

#[test]
fn int_parse_accepts_an_optional_minus_and_digits_in_range() {
    assert_prints(
        OPTION_FUNCTIONS,
        &[
            ("show_int(Int.parse(\"12\"))", "some 12"),
            ("show_int(Int.parse(\"-12\"))", "some -12"),
            ("show_int(Int.parse(\"007\"))", "some 7"),
            ("show_int(Int.parse(\"-0\"))", "some 0"),
            (
                "show_int(Int.parse(\"9223372036854775807\"))",
                "some 9223372036854775807",
            ),
            (
                "show_int(Int.parse(\"-9223372036854775808\"))",
                "some -9223372036854775808",
            ),
            ("show_int(Int.parse(\"9223372036854775808\"))", "none"),
            ("show_int(Int.parse(\"-9223372036854775809\"))", "none"),
            ("show_int(Int.parse(\"\"))", "none"),
            ("show_int(Int.parse(\"-\"))", "none"),
            ("show_int(Int.parse(\"+1\"))", "none"),
            ("show_int(Int.parse(\" 1\"))", "none"),
            ("show_int(Int.parse(\"1 \"))", "none"),
            ("show_int(Int.parse(\"1_0\"))", "none"),
            ("show_int(Int.parse(\"1.0\"))", "none"),
            ("show_int(Int.parse(\"--1\"))", "none"),
            ("show_int(Int.parse(\"1x\"))", "none"),
        ],
    );
}

#[test]
fn float_parse_follows_the_reference_form() {
    assert_prints(
        OPTION_FUNCTIONS,
        &[
            ("show_float(Float.parse(\"1.5\"))", "some 1.5"),
            ("show_float(Float.parse(\"-2.5e-1\"))", "some -0.25"),
            ("show_float(Float.parse(\"1.25E1\"))", "some 12.5"),
            ("show_float(Float.parse(\"0.1\"))", "some 0.1"),
            ("show_float(Float.parse(\"1.5x\"))", "none"),
            ("show_float(Float.parse(\"\"))", "none"),
            ("show_float(Float.parse(\"-\"))", "none"),
            ("show_float(Float.parse(\"+1\"))", "none"),
            ("show_float(Float.parse(\".5\"))", "none"),
            ("show_float(Float.parse(\"5.\"))", "none"),
            ("show_float(Float.parse(\"1e\"))", "none"),
            ("show_float(Float.parse(\"1e+\"))", "none"),
            ("show_float(Float.parse(\"nan\"))", "none"),
            ("show_float(Float.parse(\"NaN\"))", "none"),
            ("show_float(Float.parse(\"inf\"))", "none"),
            ("show_float(Float.parse(\"-infinity\"))", "none"),
            ("show_float(Float.parse(\"1_0.5\"))", "none"),
            ("show_float(Float.parse(\"1e999\"))", "none"),
        ],
    );
}

#[test]
fn decimal_parse_keeps_the_scale_and_refuses_more_than_28_digits() {
    assert_prints(
        OPTION_FUNCTIONS,
        &[
            ("show_decimal(Decimal.parse(\"2.50\"))", "some 2.50"),
            ("show_decimal(Decimal.parse(\"-0.5\"))", "some -0.5"),
            ("show_decimal(Decimal.parse(\"007.100\"))", "some 7.100"),
            ("show_decimal(Decimal.parse(\"12\"))", "some 12"),
            (
                "show_decimal(Decimal.parse(\"9999999999999999999999999999\"))",
                "some 9999999999999999999999999999",
            ),
            (
                "show_decimal(Decimal.parse(\"12345678901234567890123456789\"))",
                "none",
            ),
            (
                "show_decimal(Decimal.parse(\"0.00000000000000000000000000001\"))",
                "none",
            ),
            ("show_decimal(Decimal.parse(\"2.5e1\"))", "none"),
            ("show_decimal(Decimal.parse(\"\"))", "none"),
            ("show_decimal(Decimal.parse(\"-\"))", "none"),
            ("show_decimal(Decimal.parse(\".5\"))", "none"),
            ("show_decimal(Decimal.parse(\"5.\"))", "none"),
            ("show_decimal(Decimal.parse(\"+1\"))", "none"),
            ("show_decimal(Decimal.parse(\"1,5\"))", "none"),
        ],
    );
}

#[test]
fn float_and_decimal_to_int_give_some_only_for_whole_values_in_range() {
    assert_prints(
        OPTION_FUNCTIONS,
        &[
            ("show_int(Float.to_int(4.0f))", "some 4"),
            ("show_int(Float.to_int(negate(4.0f)))", "some -4"),
            ("show_int(Float.to_int(negate(zero())))", "some 0"),
            ("show_int(Float.to_int(2.5f))", "none"),
            ("show_int(Float.to_int(nan()))", "none"),
            ("show_int(Float.to_int(infinity()))", "none"),
            ("show_int(Float.to_int(negate(infinity())))", "none"),
            (
                "show_int(Float.to_int(9_223_372_036_854_775_808.0f))",
                "none",
            ),
            (
                "show_int(Float.to_int(negate(9_223_372_036_854_775_808.0f)))",
                "some -9223372036854775808",
            ),
            (
                "show_int(Float.to_int(4_611_686_018_427_387_904.0f))",
                "some 4611686018427387904",
            ),
            ("show_int(Decimal.to_int(2.00d))", "some 2"),
            ("show_int(Decimal.to_int(-7.0d))", "some -7"),
            ("show_int(Decimal.to_int(2.5d))", "none"),
            (
                "show_int(Decimal.to_int(9_223_372_036_854_775_807.0d))",
                "some 9223372036854775807",
            ),
            (
                "show_int(Decimal.to_int(9_223_372_036_854_775_808.0d))",
                "none",
            ),
            (
                "show_int(Decimal.to_int(-9_223_372_036_854_775_808.0d))",
                "some -9223372036854775808",
            ),
            (
                "show_int(Decimal.to_int(-9_223_372_036_854_775_809.0d))",
                "none",
            ),
        ],
    );
}

#[test]
fn non_zero_from_gives_some_for_a_value_that_is_not_zero() {
    assert_prints(
        OPTION_FUNCTIONS,
        &[
            ("show_non_zero_int(NonZero.from(5i))", "some 5"),
            ("show_non_zero_int(NonZero.from(-5i))", "some -5"),
            ("show_non_zero_int(NonZero.from(0i))", "none"),
            ("show_non_zero_float(NonZero.from(2.5f))", "some 2.5"),
            ("show_non_zero_float(NonZero.from(zero()))", "none"),
            ("show_non_zero_float(NonZero.from(negate(zero())))", "none"),
            ("show_non_zero_decimal(NonZero.from(2.50d))", "some 2.50"),
            ("show_non_zero_decimal(NonZero.from(0.00d))", "none"),
        ],
    );
}

const DIVISION_FUNCTIONS: &str = "
fn quotient(a: Int, divisor: NonZero<Int>) -> Int {
  return a / divisor;
}

fn say(number: Int) -> String {
  return \"{number}\";
}

fn divide(a: Int, b: Int) -> String {
  return match NonZero.from(b) {
    Option.Some { value } => say(quotient(a, value)),
    Option.None => \"by zero\",
  };
}

fn decimal_quotient(a: Decimal, divisor: NonZero<Decimal>) -> Decimal {
  return a / divisor;
}

fn say_decimal(number: Decimal) -> String {
  return \"{number}\";
}

fn divide_decimal(a: Decimal, b: Decimal) -> String {
  return match NonZero.from(b) {
    Option.Some { value } => say_decimal(decimal_quotient(a, value)),
    Option.None => \"by zero\",
  };
}

fn float_quotient(a: Float, divisor: NonZero<Float>) -> Float {
  return a / divisor;
}

fn say_float(number: Float) -> String {
  return \"{number}\";
}

fn divide_float(a: Float, b: Float) -> String {
  return match NonZero.from(b) {
    Option.Some { value } => say_float(float_quotient(a, value)),
    Option.None => \"by zero\",
  };
}

fn min() -> Int {
  return -9_223_372_036_854_775_807i - 1i;
}
";

#[test]
fn division_by_a_checked_divisor_gives_the_quotient_or_the_by_zero_branch() {
    assert_prints(
        DIVISION_FUNCTIONS,
        &[
            ("divide(7i, -2i)", "-3"),
            ("divide(-7i, -2i)", "3"),
            ("divide(-7i, 2i)", "-3"),
            ("divide(7i, 0i)", "by zero"),
            ("divide(min(), 1i)", "-9223372036854775808"),
            ("divide(min(), 2i)", "-4611686018427387904"),
            ("divide_decimal(10.0d, 4.0d)", "2.5"),
            (
                "divide_decimal(1.0d, -3.0d)",
                "-0.3333333333333333333333333333",
            ),
            ("divide_decimal(1.0d, 0.00d)", "by zero"),
            ("divide_float(1.0f, -8.0f)", "-0.125"),
            ("divide_float(1.0f, 0.0f)", "by zero"),
        ],
    );
}

#[test]
fn dividing_the_smallest_int_by_a_variable_minus_one_is_the_overflow_defect() {
    assert_defect_at(
        DIVISION_FUNCTIONS,
        "  let r = divide(min(), -1i);\n  Console.print(r);\n",
        "memory.defect.overflow",
        "a / divisor",
    );
}

const SUM_FUNCTIONS: &str = "
fn max() -> Int {
  return 9_223_372_036_854_775_807i;
}

fn min() -> Int {
  return -9_223_372_036_854_775_807i - 1i;
}

fn say(number: Int) -> String {
  return \"{number}\";
}

fn say_decimal(number: Decimal) -> String {
  return \"{number}\";
}

fn total(items: Array<Int>) -> Int {
  return Int.sum(items);
}

fn decimal_total(items: Array<Decimal>) -> Decimal {
  return Decimal.sum(items);
}

fn no_ints() -> Array<Int> {
  return [];
}

fn no_decimals() -> Array<Decimal> {
  return [];
}
";

#[test]
fn the_sum_of_an_array_of_ints_or_decimals_is_checked() {
    assert_prints(
        SUM_FUNCTIONS,
        &[
            ("say(total([1i, 2i, 3i]))", "6"),
            ("say(total([5i, -7i]))", "-2"),
            ("say(total(no_ints()))", "0"),
            ("say(total([max(), min()]))", "-1"),
            ("say(total([max(), -1i, 1i]))", "9223372036854775807"),
            ("say_decimal(decimal_total([1.5d, 2.25d, 0.10d]))", "3.85"),
            ("say_decimal(decimal_total([-1.50d]))", "-1.50"),
            ("say_decimal(decimal_total(no_decimals()))", "0.0"),
        ],
    );
}

#[test]
fn a_sum_that_leaves_the_range_is_the_defect_of_the_function() {
    assert_defect_at(
        SUM_FUNCTIONS,
        "  let r = say(total([max(), 1i]));\n  Console.print(r);\n",
        "prelude.int.defects",
        "Int.sum(items)",
    );
    assert_defect_at(
        SUM_FUNCTIONS,
        "  let r = say(total([min(), -1i]));\n  Console.print(r);\n",
        "prelude.int.defects",
        "Int.sum(items)",
    );
    let large = ["999_999_999_999_999_999_999_999_999.9d"; 11].join(", ");
    assert_defect_at(
        SUM_FUNCTIONS,
        &format!("  let r = say_decimal(decimal_total([{large}]));\n  Console.print(r);\n"),
        "prelude.decimal.empty",
        "Decimal.sum(items)",
    );
}

struct Sequence(u64);

impl Sequence {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 11
    }

    fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }
}

fn grouped(digits: &str) -> String {
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('_');
        }
        out.push(digit);
    }
    out
}

fn int_literal(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{}i", grouped(&value.unsigned_abs().to_string()))
}

fn decimal_literal(value: Decimal) -> String {
    let digits = value.coefficient.to_string();
    let scale = usize::from(value.scale);
    let padded = format!("{digits:0>width$}", width = scale + 1);
    let (whole, fraction) = padded.split_at(padded.len() - scale);
    let sign = if value.negative { "-" } else { "" };
    format!("{sign}{}.{fraction}d", grouped(whole))
}

fn float_literal(value: f64) -> String {
    let shown = format!("{value}");
    let (whole, fraction) = shown.split_once('.').unwrap_or((&shown, "0"));
    let (sign, whole) = whole
        .strip_prefix('-')
        .map_or(("", whole), |rest| ("-", rest));
    format!("{sign}{}.{fraction}f", grouped(whole))
}

fn random_decimal(sequence: &mut Sequence) -> Decimal {
    let digits = 1 + sequence.below(28) as u32;
    let mut coefficient = u128::from(sequence.next()) * u128::from(sequence.next());
    coefficient %= 10u128.pow(digits);
    let scale = 1 + sequence.below(28) as u8;
    Decimal {
        negative: coefficient != 0 && sequence.below(2) == 0,
        coefficient,
        scale,
    }
}

fn random_int(sequence: &mut Sequence) -> i64 {
    let bits = 1 + sequence.below(63);
    let magnitude = (sequence.next() << 13 | sequence.next()) >> (64 - bits);
    let value = magnitude as i64;
    if sequence.below(2) == 0 {
        -value
    } else {
        value
    }
}

fn random_float(sequence: &mut Sequence) -> f64 {
    let thousandths = sequence.below(2_000_000_000) as i64 - 1_000_000_000;
    thousandths as f64 / 1000.0
}

const CASES_PER_PROGRAM: usize = 250;

struct Case {
    call: String,
    constant: Option<String>,
    expected: String,
}

struct Differential {
    functions: String,
    cases: Vec<Case>,
}

fn shown(value: Value) -> String {
    text::interpolation_text(&value).expect("a printable value")
}

impl Differential {
    fn new() -> Differential {
        Differential {
            functions: String::new(),
            cases: Vec::new(),
        }
    }

    fn declare(&mut self, name: &str, parameters: &str, result: &str, expression: &str) {
        self.functions.push_str(&format!(
            "fn {name}({parameters}) -> {result} {{\n  return {expression};\n}}\n\n"
        ));
    }

    fn case(&mut self, call: &str, expected: String) {
        self.cases.push(Case {
            call: call.to_string(),
            constant: None,
            expected,
        });
    }

    fn constant_case(&mut self, call: &str, constant: &str, expected: String) {
        self.cases.push(Case {
            call: call.to_string(),
            constant: Some(constant.to_string()),
            expected,
        });
    }

    fn compile_time(chunk: &[Case]) -> Vec<(usize, String)> {
        let mut constants = String::new();
        let mut body = String::new();
        let mut indexes = Vec::new();
        for (index, case) in chunk.iter().enumerate() {
            if let Some(constant) = &case.constant {
                let slot = indexes.len();
                constants.push_str(&format!("let c{slot} = {constant};\n"));
                body.push_str(&format!("  Console.print(\"{{c{slot}}}\");\n"));
                indexes.push(index);
            }
        }
        if indexes.is_empty() {
            return Vec::new();
        }
        let compilation = tero_driver::compile(
            &project_of(&main_source(&constants, &body)),
            tero_base::BuildMode::Program,
            tero_driver::Stop::AfterLower,
        );
        assert!(
            compilation.diagnostics.is_empty(),
            "{} diagnostics, the first: {:?}",
            compilation.diagnostics.len(),
            compilation.diagnostics.first()
        );
        let core = compilation.core.expect("lowered");
        indexes
            .into_iter()
            .enumerate()
            .map(|(slot, index)| {
                let name = format!("c{slot}");
                let constant = core
                    .constants
                    .iter()
                    .find(|constant| constant.name == name)
                    .unwrap_or_else(|| panic!("{name} was not evaluated"));
                let value = text::interpolation_text(&constant.value)
                    .unwrap_or_else(|error| panic!("{name}: {error:?} {:?}", constant.value));
                (index, value)
            })
            .collect()
    }

    fn run_time(&self, chunk: &[Case]) -> Vec<String> {
        let mut body = String::new();
        for (index, case) in chunk.iter().enumerate() {
            body.push_str(&format!(
                "  let r{index} = {};\n  Console.print(\"{{r{index}}}\");\n",
                case.call
            ));
        }
        let run = run_source(&main_source(&self.functions, &body));
        assert_eq!(run.stderr, "");
        assert_eq!(run.end, exit_line(0));
        run.stdout.lines().map(str::to_string).collect()
    }

    fn assert_identical(self) {
        let mut compared_at_compile_time = 0;
        for chunk in self.cases.chunks(CASES_PER_PROGRAM) {
            let produced = self.run_time(chunk);
            assert_eq!(produced.len(), chunk.len());
            for (case, run) in chunk.iter().zip(&produced) {
                assert_eq!(run, &case.expected, "run time: {}", case.call);
            }
            for (index, compiled) in Differential::compile_time(chunk) {
                assert_eq!(
                    compiled,
                    chunk[index].expected,
                    "compile time: {}",
                    chunk[index].constant.as_deref().unwrap_or_default()
                );
                assert_eq!(produced[index], compiled, "{}", chunk[index].call);
                compared_at_compile_time += 1;
            }
        }
        assert!(compared_at_compile_time > 0);
    }
}

fn decimal_text(result: Result<Decimal, decimal::DecimalError>) -> Option<String> {
    result.ok().map(|value| shown(Value::Decimal(value)))
}

#[test]
fn decimal_operations_give_the_same_result_at_compile_time_and_in_the_wasm_runtime() {
    let mut sequence = Sequence(0x5eed);
    let mut cases = Differential::new();
    cases.declare("add", "a: Decimal, b: Decimal", "Decimal", "a + b");
    cases.declare("subtract", "a: Decimal, b: Decimal", "Decimal", "a - b");
    cases.declare("multiply", "a: Decimal, b: Decimal", "Decimal", "a * b");
    cases.declare(
        "sum_pair",
        "a: Decimal, b: Decimal",
        "Decimal",
        "Decimal.sum([a, b])",
    );
    cases.declare("same", "a: Decimal, b: Decimal", "Bool", "a == b");
    cases.declare("less", "a: Decimal, b: Decimal", "Bool", "a < b");
    cases.declare("greater_equal", "a: Decimal, b: Decimal", "Bool", "a >= b");
    cases.declare("negate", "a: Decimal", "Decimal", "-a");
    cases.declare("floor", "a: Decimal", "Decimal", "Decimal.floor(a)");
    cases.declare("ceil", "a: Decimal", "Decimal", "Decimal.ceil(a)");
    cases.declare("truncate", "a: Decimal", "Decimal", "Decimal.truncate(a)");
    cases.declare(
        "round",
        "a: Decimal, places: Int",
        "Decimal",
        "Decimal.round(a, places)",
    );
    cases.declare("text", "a: Decimal", "String", "Decimal.to_string(a)");
    cases.declare("divide_by_three", "a: Decimal", "Decimal", "a / 3.0d");
    cases.declare(
        "divide_by_seven_tenths",
        "a: Decimal",
        "Decimal",
        "a / 0.7d",
    );
    cases.declare(
        "divide_by_big",
        "a: Decimal",
        "Decimal",
        "a / 123_456_789.123456789d",
    );
    let mut kept = 0;
    while kept < 400 {
        let first = random_decimal(&mut sequence);
        let second = random_decimal(&mut sequence);
        let (a, b) = (decimal_literal(first), decimal_literal(second));
        let both = |op: &str| format!("{op}({a}, {b})");
        let literal_values = !first.negative && !second.negative;
        let first_literal = !first.negative;
        if let Some(expected) = decimal_text(decimal::add(first, second)) {
            cases.case(&both("add"), expected.clone());
            if literal_values {
                cases.constant_case(
                    &both("sum_pair"),
                    &format!("Decimal.sum([{a}, {b}])"),
                    expected,
                );
            } else {
                cases.case(&both("sum_pair"), expected);
            }
        }
        if let Some(expected) = decimal_text(decimal::subtract(first, second)) {
            cases.case(&both("subtract"), expected);
        }
        if let Some(expected) = decimal_text(decimal::multiply(first, second)) {
            cases.case(&both("multiply"), expected);
        }
        let order = decimal::compare(first, second);
        cases.case(&both("same"), shown(Value::Bool(order.is_eq())));
        cases.case(&both("less"), shown(Value::Bool(order.is_lt())));
        cases.case(&both("greater_equal"), shown(Value::Bool(order.is_ge())));
        cases.case(
            &format!("negate({a})"),
            shown(Value::Decimal(decimal::negate(first))),
        );
        let unary: [(&str, String, String); 4] = [
            (
                "floor",
                format!("Decimal.floor({a})"),
                shown(Value::Decimal(decimal::floor(first))),
            ),
            (
                "ceil",
                format!("Decimal.ceil({a})"),
                shown(Value::Decimal(decimal::ceil(first))),
            ),
            (
                "truncate",
                format!("Decimal.truncate({a})"),
                shown(Value::Decimal(decimal::truncate(first))),
            ),
            (
                "text",
                format!("Decimal.to_string({a})"),
                decimal::text(first).as_str().to_string(),
            ),
        ];
        for (name, constant, expected) in unary {
            let call = format!("{name}({a})");
            if first_literal {
                cases.constant_case(&call, &constant, expected);
            } else {
                cases.case(&call, expected);
            }
        }
        let places = sequence.below(29);
        if let Some(expected) = decimal_text(decimal::round(
            first,
            places as i64,
            decimal::Rounding::HalfEven,
        )) {
            let call = format!("round({a}, {places}i)");
            if first_literal {
                cases.constant_case(&call, &format!("Decimal.round({a}, {places}i)"), expected);
            } else {
                cases.case(&call, expected);
            }
        }
        for (name, divisor) in [
            ("divide_by_three", "3.0d"),
            ("divide_by_seven_tenths", "0.7d"),
            ("divide_by_big", "123_456_789.123456789d"),
        ] {
            let parsed = decimal::parse(divisor.trim_end_matches('d').replace('_', "").as_bytes())
                .expect("a decimal");
            if let Some(expected) = decimal_text(decimal::divide(first, parsed)) {
                cases.case(&format!("{name}({a})"), expected);
            }
        }
        kept += 1;
    }
    cases.assert_identical();
}

#[test]
fn int_operations_give_the_same_result_at_compile_time_and_in_the_wasm_runtime() {
    let mut sequence = Sequence(0x1234_5678);
    let mut cases = Differential::new();
    cases.declare("add", "a: Int, b: Int", "Int", "a + b");
    cases.declare("subtract", "a: Int, b: Int", "Int", "a - b");
    cases.declare("multiply", "a: Int, b: Int", "Int", "a * b");
    cases.declare("sum_pair", "a: Int, b: Int", "Int", "Int.sum([a, b])");
    cases.declare("negate", "a: Int", "Int", "-a");
    cases.declare("absolute", "a: Int", "Int", "Int.abs(a)");
    cases.declare("half", "a: Int", "Int", "a / 2i");
    cases.declare("over_seven", "a: Int", "Int", "a / 7i");
    cases.declare("over_big", "a: Int", "Int", "a / 1_000_003i");
    cases.declare("remainder_seven", "a: Int", "Int", "Int.remainder(a, 7i)");
    cases.declare(
        "remainder_big",
        "a: Int",
        "Int",
        "Int.remainder(a, 1_000_003i)",
    );
    cases.declare("same", "a: Int, b: Int", "Bool", "a == b");
    cases.declare("less", "a: Int, b: Int", "Bool", "a < b");
    cases.declare("less_equal", "a: Int, b: Int", "Bool", "a <= b");
    cases.declare("text", "a: Int", "String", "Int.to_string(a)");
    cases.declare("as_decimal", "a: Int", "Decimal", "Int.to_decimal(a)");
    for _ in 0..300 {
        let first = random_int(&mut sequence);
        let second = random_int(&mut sequence);
        let (a, b) = (int_literal(first), int_literal(second));
        let both = |op: &str| format!("{op}({a}, {b})");
        let int = |value: i64| shown(Value::Int(value));
        let literal = first >= 0;
        if let Some(sum) = first.checked_add(second) {
            cases.case(&both("add"), int(sum));
            if literal && second >= 0 {
                cases.constant_case(&both("sum_pair"), &format!("Int.sum([{a}, {b}])"), int(sum));
            } else {
                cases.case(&both("sum_pair"), int(sum));
            }
        }
        if let Some(difference) = first.checked_sub(second) {
            cases.case(&both("subtract"), int(difference));
        }
        if let Some(product) = first.checked_mul(second) {
            cases.case(&both("multiply"), int(product));
        }
        cases.case(&both("same"), shown(Value::Bool(first == second)));
        cases.case(&both("less"), shown(Value::Bool(first < second)));
        cases.case(&both("less_equal"), shown(Value::Bool(first <= second)));
        cases.case(&format!("negate({a})"), int(-first));
        cases.case(&format!("half({a})"), int(first / 2));
        cases.case(&format!("over_seven({a})"), int(first / 7));
        cases.case(&format!("over_big({a})"), int(first / 1_000_003));
        let unary: [(&str, String, String); 5] = [
            (
                "absolute",
                format!("Int.abs({a})"),
                int(first.checked_abs().expect("not the smallest")),
            ),
            (
                "remainder_seven",
                format!("Int.remainder({a}, 7i)"),
                int(first % 7),
            ),
            (
                "remainder_big",
                format!("Int.remainder({a}, 1_000_003i)"),
                int(first % 1_000_003),
            ),
            ("text", format!("Int.to_string({a})"), first.to_string()),
            (
                "as_decimal",
                format!("Int.to_decimal({a})"),
                shown(Value::Decimal(decimal::from_int(first))),
            ),
        ];
        for (name, constant, expected) in unary {
            let call = format!("{name}({a})");
            if literal {
                cases.constant_case(&call, &constant, expected);
            } else {
                cases.case(&call, expected);
            }
        }
    }
    cases.assert_identical();
}

#[test]
fn float_operations_give_the_same_result_at_compile_time_and_in_the_wasm_runtime() {
    let mut sequence = Sequence(0xf10a7);
    let mut cases = Differential::new();
    cases.declare("add", "a: Float, b: Float", "Float", "a + b");
    cases.declare("subtract", "a: Float, b: Float", "Float", "a - b");
    cases.declare("multiply", "a: Float, b: Float", "Float", "a * b");
    cases.declare("smaller", "a: Float, b: Float", "Float", "Float.min(a, b)");
    cases.declare("negate", "a: Float", "Float", "-a");
    cases.declare("quarter", "a: Float", "Float", "a / 4.0f");
    cases.declare("over_big", "a: Float", "Float", "a / 7_654.321f");
    cases.declare("root", "a: Float", "Float", "Float.sqrt(a)");
    cases.declare("absolute", "a: Float", "Float", "Float.abs(a)");
    cases.declare("same", "a: Float, b: Float", "Bool", "a == b");
    cases.declare("less", "a: Float, b: Float", "Bool", "a < b");
    cases.declare("greater_equal", "a: Float, b: Float", "Bool", "a >= b");
    cases.declare("text", "a: Float", "String", "Float.to_string(a)");
    for _ in 0..300 {
        let first = random_float(&mut sequence);
        let second = random_float(&mut sequence);
        let (a, b) = (float_literal(first), float_literal(second));
        let both = |op: &str| format!("{op}({a}, {b})");
        let float = |value: f64| {
            text::float_text(value)
                .ok()
                .map(|text| text.as_str().to_string())
        };
        let literal = first >= 0.0;
        if let Some(expected) = float(first + second) {
            cases.case(&both("add"), expected);
        }
        if let Some(expected) = float(first.min(second)) {
            if literal && second >= 0.0 {
                cases.constant_case(&both("smaller"), &format!("Float.min({a}, {b})"), expected);
            } else {
                cases.case(&both("smaller"), expected);
            }
        }
        if let Some(expected) = float(first - second) {
            cases.case(&both("subtract"), expected);
        }
        if let Some(expected) = float(first * second) {
            cases.case(&both("multiply"), expected);
        }
        if let Some(expected) = float(-first) {
            cases.case(&format!("negate({a})"), expected);
        }
        if let Some(expected) = float(first / 4.0) {
            cases.case(&format!("quarter({a})"), expected);
        }
        if let Some(expected) = float(first / 7_654.321) {
            cases.case(&format!("over_big({a})"), expected);
        }
        let mut unary = Vec::new();
        if first > 0.0
            && let Some(expected) = float(first.sqrt())
        {
            unary.push(("root", format!("Float.sqrt({a})"), expected));
        }
        if let Some(expected) = float(first.abs()) {
            unary.push(("absolute", format!("Float.abs({a})"), expected));
        }
        if let Some(expected) = float(first) {
            unary.push(("text", format!("Float.to_string({a})"), expected));
        }
        for (name, constant, expected) in unary {
            let call = format!("{name}({a})");
            if literal {
                cases.constant_case(&call, &constant, expected);
            } else {
                cases.case(&call, expected);
            }
        }
        cases.case(&both("same"), shown(Value::Bool(first == second)));
        cases.case(&both("less"), shown(Value::Bool(first < second)));
        cases.case(&both("greater_equal"), shown(Value::Bool(first >= second)));
    }
    cases.assert_identical();
}

const STRUCTURES: &str = "
type Line = {
  name: String,
  amount: Decimal,
};

fn same(first: Line, second: Line) -> Bool {
  return first == second;
}

fn before(first: Decimal, second: Decimal) -> Bool {
  return first < second;
}
";

#[test]
fn records_holding_decimals_compare_by_value() {
    assert_prints(
        STRUCTURES,
        &[
            (
                "same(Line { name: \"a\", amount: 1.0d }, Line { name: \"a\", amount: 1.00d })",
                "true",
            ),
            (
                "same(Line { name: \"a\", amount: 1.0d }, Line { name: \"a\", amount: 1.01d })",
                "false",
            ),
            (
                "same(Line { name: \"a\", amount: 1.0d }, Line { name: \"b\", amount: 1.0d })",
                "false",
            ),
            ("before(1.5d, 2.0d)", "true"),
        ],
    );
}

const MAP_KEYS: &str = "
fn table() -> Map<Decimal, String> {
  return Map.insert(Map.insert(Map.empty<Decimal, String>(), 1.5d, \"one and a half\"), 2.0d, \"two\");
}

fn lookup(key: Decimal) -> String {
  return match Map.get(table(), key) {
    Option.Some { value } => value,
    Option.None => \"missing\",
  };
}
";

#[test]
fn a_decimal_key_finds_its_entry_whatever_the_scale() {
    assert_prints(
        MAP_KEYS,
        &[
            ("lookup(1.50d)", "one and a half"),
            ("lookup(2.000d)", "two"),
            ("lookup(2.5d)", "missing"),
        ],
    );
}

fn failure_of(report: &str, constructor: &str) -> Run {
    let source = format!(
        "type Bad = | Over {{ {report} }};\n\nfails Bad\nfn main() -> ExitCode {{\n  fail Bad.Over {{ {constructor} }};\n}}\n"
    );
    run_source(&source)
}

#[test]
fn the_report_of_a_failure_writes_decimals_and_floats_in_literal_syntax() {
    let run = failure_of(
        "amount: Decimal, ratio: Float",
        "amount: 12.50d, ratio: 0.5f",
    );
    assert_eq!(run.stderr, "Bad.Over { amount: 12.50d, ratio: 0.5f }\n");
    assert_eq!(run.end, exit_line(1));
}

#[test]
fn the_report_of_a_failure_writes_a_whole_float_with_a_point_and_groups_its_digits() {
    let run = failure_of(
        "small: Float, large: Float",
        "small: 2.0f, large: 1_234_567.0f",
    );
    assert_eq!(
        run.stderr,
        "Bad.Over { small: 2.0f, large: 1_234_567.0f }\n"
    );
    assert_eq!(run.end, exit_line(1));
}

#[test]
fn the_report_of_a_failure_holding_a_float_with_no_literal_form_stops_with_the_text_rule() {
    let run = failure_of(
        "ratio: Float",
        "ratio: 1_000_000_000_000_000_000_000_000_000_000.0f",
    );
    assert!(
        run.end.contains("lexical.interpolation.text"),
        "{}",
        run.end
    );
}

#[test]
fn a_float_in_a_shared_constant_is_printed_and_reported_in_the_same_forms() {
    let source = "type Reading = {\n  ratio: Float,\n  samples: Array<Float>,\n};\n\nlet reading = Reading { ratio: 2.0f, samples: [0.001f, 1_000.0f] };\nlet again = reading;\n\ntype Bad = | Over { reading: Reading };\n\nfails Bad\nfn main() -> ExitCode {\n  let value = again.ratio;\n  Console.print(\"{value}\");\n  let small = Float.to_string(0.001f);\n  Console.print(small);\n  fail Bad.Over { reading: again };\n}\n";
    let run = run_source(
        &format!("from \"@tero/host\" import {{ Console, native_console }};\n\n{source}").replace(
            "fn main() -> ExitCode {\n",
            "fn main() -> ExitCode {\n  with native_console();\n",
        ),
    );
    assert_eq!(run.stdout, "2.0\n0.001\n");
    assert_eq!(
        run.stderr,
        "Bad.Over { reading: Reading { ratio: 2.0f, samples: [0.001f, 1_000.0f] } }\n"
    );
    assert_eq!(run.end, exit_line(1));
}

#[test]
fn a_minus_before_a_non_zero_literal_makes_a_negative_divisor() {
    assert_prints(
        "",
        &[
            ("7i / -2i", "-3"),
            ("-7i / -2i", "3"),
            ("Int.remainder(-7i, -2i)", "-1"),
            ("7.5f / -2.5f", "-3.0"),
            ("10.00d / -4.00d", "-2.5"),
        ],
    );
}

#[test]
fn a_decimal_division_keeps_28_digits_or_28_decimal_places_whichever_gives_fewer() {
    assert_prints(
        "",
        &[
            ("1.0d / 3_000.0d", "0.0003333333333333333333333333"),
            ("1.0d / 3.0d", "0.3333333333333333333333333333"),
            ("2.0d / 3_000.0d", "0.0006666666666666666666666667"),
            (
                "1.0d / 300_000_000_000_000_000_000.0d",
                "0.0000000000000000000033333333",
            ),
            (
                "1.0d / 100_000_000_000_000_000_000_000_000.0d",
                "0.00000000000000000000000001",
            ),
        ],
    );
}
