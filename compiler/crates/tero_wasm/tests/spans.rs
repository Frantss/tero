mod support;

use support::*;
use tero_core::{DefectSite, Expr, PrimOp, Program, Stmt};
use tero_wasm::EmitError;

fn ordering_of_bool(statement: Span, construct: Option<Span>) -> Program {
    let value = Expr::Prim {
        op: PrimOp::Less(BOOL),
        args: vec![boolean(false), boolean(true)],
        defect: construct.map(|span| DefectSite {
            rule: tero_rules::expressions::comparison::DURATION_ORDER,
            span,
        }),
    };
    let statements = vec![Stmt::Let {
        local: tero_core::LocalId(1),
        value,
        span: statement,
    }];
    program(
        vec![console_main(&[("less", BOOL)], statements, exit_success())],
        0,
    )
}

type Span = tero_base::Span;

fn failure_span(program: &Program) -> Span {
    match tero_wasm::emit(program, &sources()) {
        Err(EmitError::NotImplemented {
            span: Some(span), ..
        }) => span,
        other => panic!("an unsupported construct with a span, not {other:?}"),
    }
}

#[test]
fn an_unsupported_operation_reports_its_own_span_and_not_the_statement_that_holds_it() {
    let statement = span(30, 80);
    let construct = span(50, 60);
    assert_eq!(
        failure_span(&ordering_of_bool(statement, Some(construct))),
        construct
    );
}

#[test]
fn an_unsupported_operation_without_a_span_of_its_own_reports_the_statement() {
    let statement = span(30, 80);
    assert_eq!(failure_span(&ordering_of_bool(statement, None)), statement);
}
