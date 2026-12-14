use tero_base::Value;
use tero_types::{Binding, Constructor, Decision, Projection, Test};

mod support;

use support::*;

#[test]
fn a_match_on_an_option_switches_on_the_variant_and_binds_the_field() {
    let mut f = fixture(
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
    let value = bind(
        &f,
        "value",
        place(
            0,
            vec![Projection::VariantField {
                variant: 0,
                field: 0,
            }],
        ),
    );
    plan(
        &mut f,
        0,
        &[("Option", &["Int"])],
        2,
        switch(
            place(0, vec![]),
            vec![
                (Constructor::Variant(0), arm_with(0, vec![value])),
                (Constructor::Variant(1), arm(1)),
            ],
            None,
        ),
    );
    let program = lower_fixture(&f);
    snapshot("match_option", &program);
}

#[test]
fn int_ranges_and_equality_tests_become_switches_and_ifs() {
    let mut f = fixture(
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
    single_plan(
        &mut f,
        0,
        "Int",
        4,
        Decision::Test {
            place: place(0, vec![]),
            test: Test::IntRange {
                low: i64::MIN,
                high: 0,
            },
            then: Box::new(arm(0)),
            otherwise: Box::new(Decision::Test {
                place: place(0, vec![]),
                test: Test::IntRange { low: 1, high: 13 },
                then: Box::new(arm(1)),
                otherwise: Box::new(Decision::Test {
                    place: place(0, vec![]),
                    test: Test::Equal(Value::Int(14)),
                    then: Box::new(arm(2)),
                    otherwise: Box::new(arm(3)),
                }),
            }),
        },
    );
    let program = lower_fixture(&f);
    snapshot("match_int_ranges", &program);
}

#[test]
fn a_string_match_uses_string_cases_and_a_template_binds_its_capture() {
    let mut f = fixture(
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
    let number = bind(
        &f,
        "number",
        place(
            0,
            vec![Projection::TemplateCapture {
                template: 0,
                capture: 0,
            }],
        ),
    );
    let string = f.ty_of("String", &[]);
    f.set_plan(
        0,
        tero_types::DecisionPlan {
            scrutinees: vec![string],
            arms: 3,
            templates: vec![vec![
                tero_types::TemplatePiece::Text("inv_".to_string()),
                tero_types::TemplatePiece::Capture,
            ]],
            tree: Decision::Test {
                place: place(0, vec![]),
                test: Test::Equal(Value::String("none".to_string())),
                then: Box::new(arm(0)),
                otherwise: Box::new(Decision::Test {
                    place: place(0, vec![]),
                    test: Test::Template(0),
                    then: Box::new(arm_with(1, vec![number])),
                    otherwise: Box::new(arm(2)),
                }),
            },
        },
    );
    let program = lower_fixture(&f);
    snapshot("match_string_and_template", &program);
}

#[test]
fn a_guard_continues_at_the_otherwise_branch_when_it_fails() {
    let mut f = fixture(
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
    let exact = Binding {
        local: f.local_named("exact"),
        place: place(0, vec![]),
    };
    single_plan(
        &mut f,
        0,
        "Int",
        2,
        Decision::Arm {
            arm: 0,
            bindings: vec![exact],
            guarded: true,
            otherwise: Some(Box::new(arm(1))),
        },
    );
    let program = lower_fixture(&f);
    snapshot("match_guard", &program);
}

#[test]
fn a_let_with_a_record_pattern_binds_the_fields_of_its_value() {
    let mut f = fixture(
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
    let id = bind(&f, "id", place(0, vec![Projection::Field(0)]));
    let amount = bind(&f, "amount", place(0, vec![Projection::Field(1)]));
    plan(
        &mut f,
        0,
        &[("Invoice", &[])],
        1,
        arm_with(0, vec![id, amount]),
    );
    let program = lower_fixture(&f);
    snapshot("let_record_pattern", &program);
}

#[test]
fn a_statement_match_in_tail_position_ends_its_arms_with_tail_calls() {
    let mut f = fixture(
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
    single_plan(
        &mut f,
        0,
        "Int",
        2,
        Decision::Test {
            place: place(0, vec![]),
            test: Test::IntRange {
                low: i64::MIN,
                high: 0,
            },
            then: Box::new(arm(0)),
            otherwise: Box::new(arm(1)),
        },
    );
    let program = lower_fixture(&f);
    snapshot("match_statement_tail", &program);
    assert!(tero_core::print_program(&program).contains("tailcall"));
}

#[test]
fn a_union_error_is_matched_by_member_through_a_union_projection() {
    let mut f = fixture(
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
    let value = bind(
        &f,
        "value",
        place(
            0,
            vec![Projection::VariantField {
                variant: 0,
                field: 0,
            }],
        ),
    );
    let error = bind(
        &f,
        "error",
        place(
            0,
            vec![Projection::VariantField {
                variant: 1,
                field: 0,
            }],
        ),
    );
    let int = f.ty_of("Int", &[]);
    let pay = f.ty_of("PayFailure", &[]);
    let wrap = f.ty_of("WrapFailure", &[]);
    let union = f.typed.types.union(&[pay, wrap]).expect("a union");
    let result = f.ty_of("Result", &[int, union]);
    f.set_plan(
        0,
        tero_types::DecisionPlan {
            scrutinees: vec![result],
            arms: 2,
            templates: vec![],
            tree: switch(
                place(0, vec![]),
                vec![
                    (Constructor::Variant(0), arm_with(0, vec![value])),
                    (Constructor::Variant(1), arm_with(1, vec![error])),
                ],
                None,
            ),
        },
    );
    let inner_scrutinee = union;
    f.set_plan(
        1,
        tero_types::DecisionPlan {
            scrutinees: vec![inner_scrutinee],
            arms: 2,
            templates: vec![],
            tree: switch(
                place(0, vec![]),
                vec![
                    (Constructor::UnionMember(0), arm(0)),
                    (Constructor::UnionMember(1), arm(1)),
                ],
                None,
            ),
        },
    );
    let program = lower_fixture(&f);
    snapshot("match_union_members", &program);
}
