mod support;

use support::*;
use tero_core::{TimeKind, TypeKind};

type Wanted = Box<dyn Fn(&TypeKind) -> bool>;

fn main_with(statements: &str) -> String {
    format!("fn main() -> ExitCode {{\n  {statements}\n  return ExitCode.Success;\n}}\n")
}

fn has_type(program: &tero_core::Program, wanted: impl Fn(&TypeKind) -> bool) -> bool {
    program.types.iter().any(|def| wanted(&def.kind))
}

#[test]
fn a_literal_that_is_the_only_use_of_its_type_registers_the_type() {
    let cases: Vec<(&str, Wanted)> = vec![
        ("let _ = 1.5f;", Box::new(|k| matches!(k, TypeKind::Float))),
        (
            "let _ = 1.5d;",
            Box::new(|k| matches!(k, TypeKind::Decimal)),
        ),
        ("let _ = true;", Box::new(|k| matches!(k, TypeKind::Bool))),
        ("let _ = ();", Box::new(|k| matches!(k, TypeKind::Unit))),
        (
            "let _ = \"text\";",
            Box::new(|k| matches!(k, TypeKind::String)),
        ),
        (
            "let _ = @2026-12-14;",
            Box::new(|k| matches!(k, TypeKind::Time(TimeKind::Date))),
        ),
        (
            "let _ = @09:00;",
            Box::new(|k| matches!(k, TypeKind::Time(TimeKind::Time))),
        ),
        (
            "let _ = @2026-12-14T09:00;",
            Box::new(|k| matches!(k, TypeKind::Time(TimeKind::DateTime))),
        ),
        (
            "let _ = @2026-12-14T08:00:00Z;",
            Box::new(|k| matches!(k, TypeKind::Time(TimeKind::Instant))),
        ),
        ("let _ = -1.5f;", Box::new(|k| matches!(k, TypeKind::Float))),
    ];
    for (statements, wanted) in cases {
        let program = lowered(&main_with(statements));
        assert!(
            has_type(&program, wanted),
            "{statements}: the type of the literal is registered"
        );
    }
}

#[test]
fn a_literal_in_a_pattern_registers_its_type() {
    let program = lowered(&main_with(
        "let _ = match @2026-12-14 { @2026-12-14 => 1i, _ => 2i };",
    ));
    assert!(has_type(&program, |k| matches!(
        k,
        TypeKind::Time(TimeKind::Date)
    )));
}

#[test]
fn a_type_reached_only_through_a_library_result_is_registered() {
    let cases: Vec<(&str, Wanted)> = vec![
        (
            "let _ = Float.to_string(1.125f);",
            Box::new(|k| matches!(k, TypeKind::Float)),
        ),
        (
            "let _ = Decimal.to_string(1.5d);",
            Box::new(|k| matches!(k, TypeKind::Decimal)),
        ),
        (
            "let _ = Duration.seconds(5i);",
            Box::new(|k| matches!(k, TypeKind::Time(TimeKind::Duration))),
        ),
        (
            "let _ = Date.to_year_month(@2026-12-14);",
            Box::new(|k| matches!(k, TypeKind::Time(TimeKind::YearMonth))),
        ),
        (
            "let _ = Date.to_month_day(@2026-12-14);",
            Box::new(|k| matches!(k, TypeKind::Time(TimeKind::MonthDay))),
        ),
    ];
    for (statements, wanted) in cases {
        let program = lowered(&main_with(statements));
        assert!(has_type(&program, wanted), "{statements}");
    }
}
