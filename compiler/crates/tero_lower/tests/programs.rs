mod support;

use support::*;
use tero_base::{BuildMode, Code, Pass};
use tero_core::Program;
use tero_driver::{Stop, compile};

fn compile_program(name: &str) -> (Vec<String>, Vec<Code>, Option<Program>) {
    let compilation = compile(&read_program(name), BuildMode::Program, Stop::AfterLower);
    let messages = compilation
        .diagnostics
        .iter()
        .map(|d| d.render(&compilation.sources))
        .collect();
    let codes = compilation.diagnostics.iter().map(|d| d.code).collect();
    (messages, codes, compilation.core)
}

fn snapshot_of(name: &str) -> String {
    programs_root()
        .join(name)
        .join("expected.core")
        .to_string_lossy()
        .to_string()
}

fn lowers_and_validates(name: &str) {
    let (messages, _, core) = compile_program(name);
    assert!(messages.is_empty(), "{name}: {}", messages.join("\n"));
    let core = core.unwrap_or_else(|| panic!("{name} does not lower"));
    tero_core::validate(&core).expect("a valid program");
    snapshot_at(&snapshot_of(name), &core);
}

#[test]
fn hello_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("hello");
}

#[test]
fn greeter_lowers_validates_and_matches_its_snapshot() {
    lowers_and_validates("greeter");
}

fn waits_for_matching(name: &str) {
    let (_, codes, core) = compile_program(name);
    if let Some(core) = core {
        tero_core::validate(&core).expect("a valid program");
        snapshot_at(&snapshot_of(name), &core);
        return;
    }
    assert!(
        codes
            .iter()
            .all(|code| matches!(code, Code::NotImplemented(Pass::Matching))),
        "{name} stops for another reason: {codes:?}"
    );
}

#[test]
fn stages_waits_for_the_matching_pass() {
    waits_for_matching("stages");
}

#[test]
fn refunds_waits_for_the_matching_pass() {
    waits_for_matching("refunds");
}

#[test]
fn refunds_lowers_through_the_real_front_end_with_hand_written_plans() {
    use tero_types::Projection;
    let source = std::fs::read_to_string(programs_root().join("refunds/app/main.tero")).unwrap();
    let mut f = fixture(&source);
    single_plan(
        &mut f,
        0,
        "Int",
        3,
        Decision::Test {
            place: place(0, vec![]),
            test: Test::IntRange {
                low: i64::MIN,
                high: -1,
            },
            then: Box::new(arm(0)),
            otherwise: Box::new(Decision::Test {
                place: place(0, vec![]),
                test: Test::IntRange { low: 0, high: 100 },
                then: Box::new(arm(1)),
                otherwise: Box::new(arm(2)),
            }),
        },
    );
    let int = f.ty_of("Int", &[]);
    let failure = f.ty_of("RefundFailure", &[]);
    let result = f.ty_of("Result", &[int, failure]);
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
    let limit = bind(
        &f,
        "limit",
        place(
            0,
            vec![
                Projection::VariantField {
                    variant: 1,
                    field: 0,
                },
                Projection::VariantField {
                    variant: 0,
                    field: 0,
                },
            ],
        ),
    );
    let error = place(
        0,
        vec![Projection::VariantField {
            variant: 1,
            field: 0,
        }],
    );
    f.set_plan(
        1,
        DecisionPlan {
            scrutinees: vec![result],
            arms: 3,
            templates: vec![],
            tree: switch(
                place(0, vec![]),
                vec![
                    (Constructor::Variant(0), arm_with(0, vec![value])),
                    (
                        Constructor::Variant(1),
                        switch(
                            error,
                            vec![
                                (Constructor::Variant(0), arm_with(2, vec![limit])),
                                (Constructor::Variant(1), arm(1)),
                            ],
                            None,
                        ),
                    ),
                ],
                None,
            ),
        },
    );
    let program = lower_fixture(&f);
    snapshot("refunds_with_hand_written_plans", &program);
}
