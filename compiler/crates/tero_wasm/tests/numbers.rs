mod support;

use support::*;
use tero_core::{Expr, PrimOp};

const DEFECT_LINE: &str = r#"{"event":"defect","end":{"kind":"defect","defect":{"rule":"memory.defect.overflow","site":{"path":"app/main.tero","line":2,"column":1}}}}"#;

fn prim(op: PrimOp, args: Vec<tero_core::Operand>) -> Expr {
    Expr::Prim {
        op,
        args,
        defect: None,
    }
}

fn show(value: u32, shown: u32) -> Vec<tero_core::Stmt> {
    vec![
        let_(
            shown,
            Expr::Interpolate {
                parts: vec![int_part(local(value))],
            },
        ),
        print(
            tero_core::EvidenceRef::Installed(tero_core::RegionId(0)),
            local(shown),
        ),
    ]
}

fn quotient_program(dividend: i64, divisor: i64) -> tero_core::Program {
    let mut statements = vec![let_(
        1,
        prim(PrimOp::IntDivide, vec![int(dividend), int(divisor)]),
    )];
    statements.extend(show(1, 2));
    let main = console_main(
        &[("quotient", INT), ("shown", STRING)],
        statements,
        exit_success(),
    );
    program(vec![main], 0)
}

#[test]
fn int_division_rounds_toward_zero_for_negative_divisors() {
    for (dividend, divisor, expected) in [
        (7, -2, "-3"),
        (-7, -2, "3"),
        (-7, 2, "-3"),
        (i64::MAX, -1, "-9223372036854775807"),
        (i64::MIN, 1, "-9223372036854775808"),
        (i64::MIN, -2, "4611686018427387904"),
        (0, -5, "0"),
    ] {
        let bytes = emit_valid(&quotient_program(dividend, divisor));
        let (written, rest) = printed(&run_everywhere("quotient", &bytes, &Host::Web));
        assert_eq!(written, format!("{expected}\n"), "{dividend} / {divisor}");
        assert_eq!(rest, [exit_line(0)]);
    }
}

#[test]
fn dividing_the_smallest_int_by_minus_one_is_the_overflow_defect() {
    let bytes = emit_valid(&quotient_program(i64::MIN, -1));
    let (written, rest) = printed(&run_everywhere(
        "minimum-over-minus-one",
        &bytes,
        &Host::Web,
    ));
    assert_eq!(written, "");
    assert_eq!(rest, [DEFECT_LINE]);
}

#[test]
fn an_int_operation_without_a_defect_site_reports_overflow_at_its_statement() {
    for (op, first, second) in [
        (PrimOp::IntAdd, i64::MAX, 1),
        (PrimOp::IntSubtract, i64::MIN, 1),
        (PrimOp::IntMultiply, i64::MAX, 2),
        (PrimOp::IntNegate, i64::MIN, 0),
    ] {
        let args = if matches!(op, PrimOp::IntNegate) {
            vec![int(first)]
        } else {
            vec![int(first), int(second)]
        };
        let main = console_main(
            &[("result", INT)],
            vec![let_(1, prim(op, args))],
            exit_success(),
        );
        let bytes = emit_valid(&program(vec![main], 0));
        let (_, rest) = printed(&run_everywhere("fallback", &bytes, &Host::Web));
        assert_eq!(rest, [DEFECT_LINE], "{op:?}");
    }
}

#[test]
fn bool_equality_and_negation_decide_a_condition() {
    let statements = vec![
        let_(
            1,
            prim(PrimOp::Equal(BOOL), vec![boolean(true), boolean(true)]),
        ),
        let_(
            2,
            prim(PrimOp::NotEqual(BOOL), vec![boolean(true), boolean(false)]),
        ),
        let_(3, prim(PrimOp::Not, vec![local(1)])),
        let_(
            4,
            Expr::If {
                condition: local(3),
                then: block(vec![], yield_operand(int(1))),
                otherwise: block(vec![], yield_operand(int(2))),
                result: INT,
            },
        ),
        let_(
            5,
            Expr::If {
                condition: local(2),
                then: block(vec![], yield_operand(int(10))),
                otherwise: block(vec![], yield_operand(int(20))),
                result: INT,
            },
        ),
    ];
    let mut all = statements;
    all.extend(show(4, 6));
    all.extend(show(5, 7));
    let main = console_main(
        &[
            ("same", BOOL),
            ("differs", BOOL),
            ("flipped", BOOL),
            ("first", INT),
            ("second", INT),
            ("shown", STRING),
            ("shown_second", STRING),
        ],
        all,
        exit_success(),
    );
    let bytes = emit_valid(&program(vec![main], 0));
    let (written, rest) = printed(&run_everywhere("bool-equality", &bytes, &Host::Web));
    assert_eq!(written, "2\n10\n");
    assert_eq!(rest, [exit_line(0)]);
}
