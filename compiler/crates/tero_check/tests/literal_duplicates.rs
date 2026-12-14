mod app;

use app::*;

const DUPLICATE: &str = "[types.map.duplicate] undecided";

fn rejects(statements: &str, count: usize) {
    rejected(&pure_program("", statements), &vec![DUPLICATE; count]);
}

#[test]
fn two_spellings_of_one_decimal_are_one_item() {
    rejects("let _ = #[1.0d, 1.00d];", 1);
    rejects("let _ = #{ 2.5d: 1i, 2.50d: 2i };", 1);
    rejects("let _ = #[0.0d, 0.00d, 0.000d];", 2);
}

#[test]
fn two_spellings_of_one_number_are_one_item() {
    rejects("let _ = #[1.0f, 1.00f];", 1);
    rejects("let _ = #[1_000i, 1_000i];", 1);
    rejects("let _ = #[0.50f, 0.5f];", 1);
}

#[test]
fn two_spellings_of_one_time_are_one_item() {
    rejects("let _ = #[@09:00, @09:00:00, @09:00:00.000];", 2);
    rejects(
        "let _ = #[@2026-12-14T08:00:00Z, @2026-12-14T09:00:00+01:00];",
        1,
    );
    rejects("let _ = #[@2026-12-14T09:00, @2026-12-14T09:00:00];", 1);
}

#[test]
fn two_spellings_of_one_string_are_one_item() {
    rejects("let _ = #[\"a\\nb\", \"a\\nb\"];", 1);
    rejects("let _ = #{ \"x\": 1i, \"x\": 2i };", 1);
}

#[test]
fn different_values_stay_distinct() {
    accepted(&pure_program(
        "",
        "let _ = #[1.0d, 1.01d];\n  let _ = #[1.0f, 1.5f];\n  let _ = #{ 1.0d: 1i, 1.5d: 2i };\n  let _ = #[@09:00, @09:01];\n  let _ = #[@2026-12-14T08:00:00Z, @2026-12-14T08:00:01Z];\n  let _ = #[\"a\", \"A\", \"a \"];",
    ));
}
