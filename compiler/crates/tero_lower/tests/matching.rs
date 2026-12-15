mod support;

use support::*;

#[test]
fn a_match_on_an_option_switches_on_the_variant_and_binds_the_field() {
    let program = lowered(
        r#"fn value_or(option: Option<Int>, fallback: Int) -> Int {
  return match option {
    Option.Some { value } => value,
    Option.None => fallback,
  };
}

fn main() -> ExitCode {
  let kept = value_or(Option.Some { value: 3i }, 0i);
  return ExitCode.Failure { code: kept };
}
"#,
    );
    snapshot("match_option", &program);
}

#[test]
fn int_ranges_and_equality_tests_become_switches_and_ifs() {
    let program = lowered(
        r#"fn stage(days: Int) -> Int {
  return match days {
    ..=0i => 0i,
    1i..=13i => 1i,
    14i => 2i,
    _ => 3i,
  };
}

fn main() -> ExitCode {
  let level = stage(20i);
  return ExitCode.Failure { code: level };
}
"#,
    );
    snapshot("match_int_ranges", &program);
}

#[test]
fn decimal_literals_and_ranges_become_comparisons_in_one_if_each() {
    let program = lowered(
        r#"fn band(amount: Decimal) -> Int {
  return match amount {
    0.0d => 0i,
    ..=-0.01d => 1i,
    0.01d..=9.99d => 2i,
    10.0d.. => 3i,
    _ => 4i,
  };
}

fn main() -> ExitCode {
  let level = band(20.0d);
  return ExitCode.Failure { code: level };
}
"#,
    );
    snapshot("match_decimal_ranges", &program);
}

#[test]
fn an_array_rest_in_the_middle_reads_items_from_both_ends_and_slices_between() {
    let program = lowered(
        r#"fn ends(items: Array<Int>) -> Int {
  return match items {
    [] => 0i,
    [only] => only,
    [first, ...middle, last] => first + last + Array.length(middle),
  };
}

fn peel(items: Array<Int>, sum: Int) -> Int {
  return match items {
    [...init, last] => peel(init, sum + last),
    [] => sum,
  };
}

fn main() -> ExitCode {
  let total = ends([1i, 2i, 3i]) + peel([4i, 5i], 0i);
  return ExitCode.Failure { code: total };
}
"#,
    );
    snapshot("match_array_rest_anywhere", &program);
}

#[test]
fn a_string_match_uses_string_cases_and_a_template_binds_its_capture() {
    let program = lowered(
        r#"fn code(text: String) -> Int {
  return match text {
    "none" => 0i,
    "inv_{number}" => 1i,
    _ => 2i,
  };
}

fn main() -> ExitCode {
  let value = code("inv_7");
  return ExitCode.Failure { code: value };
}
"#,
    );
    snapshot("match_string_and_template", &program);
}

#[test]
fn a_guard_continues_at_the_otherwise_branch_when_it_fails() {
    let program = lowered(
        r#"fn grade(score: Int, bonus: Int) -> Int {
  return match score {
    exact when exact + bonus > 10i => 1i,
    _ => 0i,
  };
}

fn main() -> ExitCode {
  let value = grade(5i, 7i);
  return ExitCode.Failure { code: value };
}
"#,
    );
    snapshot("match_guard", &program);
}

#[test]
fn a_let_with_a_record_pattern_binds_the_fields_of_its_value() {
    let program = lowered(
        r#"type Invoice = {
  id: String,
  amount: Int,
};

fn amount_of(invoice: Invoice) -> Int {
  let Invoice { id, amount } = invoice;
  return amount;
}

fn main() -> ExitCode {
  let value = amount_of(Invoice { id: "a", amount: 3i });
  return ExitCode.Failure { code: value };
}
"#,
    );
    snapshot("let_record_pattern", &program);
}

#[test]
fn a_statement_match_in_tail_position_ends_its_arms_with_tail_calls() {
    let program = lowered(
        r#"fn count_down(n: Int) -> Unit {
  match n {
    ..=0i => (),
    _ => count_down(n - 1i),
  };
}

fn main() -> ExitCode {
  count_down(3i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("match_statement_tail", &program);
    assert!(tero_core::print_program(&program).contains("tailcall"));
}

#[test]
fn a_union_error_is_matched_by_member_through_a_union_projection() {
    let program = lowered(
        r#"type PayFailure =
  | Declined;

type WrapFailure =
  | Wrapped { cause: String };

fn describe(result: Result<Int, PayFailure | WrapFailure>) -> Int {
  return match result {
    Result.Ok { value } => value,
    Result.Err { error } => match error {
      PayFailure => 1i,
      WrapFailure => 2i,
    },
  };
}

fn main() -> ExitCode {
  let value = describe(Result.Ok { value: 3i });
  return ExitCode.Failure { code: value };
}
"#,
    );
    snapshot("match_union_members", &program);
}

#[test]
fn nested_patterns_of_variants_and_records_are_followed_through_the_plan() {
    let program = lowered(
        r#"type Failure =
  | TooLarge { limit: Int }
  | Negative;

fn describe(result: Result<Int, Failure>) -> Int {
  return match result {
    Result.Ok { value } => value,
    Result.Err { error: Failure.Negative } => 0i,
    Result.Err { error: Failure.TooLarge { limit } } => limit,
  };
}

fn main() -> ExitCode {
  let value = describe(Result.Err { error: Failure.TooLarge { limit: 4i } });
  return ExitCode.Failure { code: value };
}
"#,
    );
    snapshot("match_nested_patterns", &program);
}

#[test]
fn an_or_pattern_let_follows_every_leaf_of_its_plan() {
    let program = lowered(
        r#"type Shape =
  | Circle { radius: Int }
  | Square { side: Int };

fn size(shape: Shape) -> Int {
  let Shape.Circle { radius: extent } | Shape.Square { side: extent } = shape;
  return extent;
}

fn main() -> ExitCode {
  let value = size(Shape.Circle { radius: 5i });
  return ExitCode.Failure { code: value };
}
"#,
    );
    snapshot("let_or_pattern", &program);
}
