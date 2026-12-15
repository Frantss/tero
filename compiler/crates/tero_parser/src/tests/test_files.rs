use tero_ast::{CheckArg, Item, PatternKind, Stmt, TestStmt};
use tero_base::FileKind;

use super::support::{accepts_as, parse_as, rejects_as};

fn accepts_test(source: &str) -> tero_ast::FileAst {
    accepts_as(source, FileKind::Test)
}

#[test]
fn a_test_has_a_name_and_a_body() {
    let ast = accepts_test(
        "from \"@tero/test\" import { Expect } ;\ntest \"the_customer_receives_one_reminder\" {\n with MailWorld . run ( ) ;\n let world = MailWorld . start ( ) ;\n try Expect . equal ( Array . length ( received ) , 1i ) ;\n}",
    );
    let Item::Test(test) = &ast.items[0] else {
        panic!("a test");
    };
    assert!(!test.integration);
    assert_eq!(test.body.statements.len(), 3);
    assert!(matches!(
        test.body.statements[0],
        TestStmt::Stmt(Stmt::With(_))
    ));
}

#[test]
fn an_integration_test_is_marked() {
    let ast = accepts_test("integration test \"real\" { try Expect . equal ( a , b ) ; }");
    let Item::Test(test) = &ast.items[0] else {
        panic!("a test");
    };
    assert!(test.integration);
}

#[test]
fn a_suite_has_parameters_and_cases() {
    let ast = accepts_test(
        "suite StageFor ( days : Int , expected : Stage ) {\n \"gives_the_expected_stage\" {\n try Expect . equal ( Stage . for_days ( days ) , expected ) ;\n }\n}",
    );
    let Item::Suite(suite) = &ast.items[0] else {
        panic!("a suite");
    };
    assert_eq!(suite.params.len(), 2);
    assert_eq!(suite.cases.len(), 1);
}

#[test]
fn a_suite_takes_a_needs_line_and_no_parameters() {
    let ast = accepts_test(
        "needs Clock\nsuite Contract { \"works\" { try Expect . equal ( a , b ) ; } }",
    );
    let Item::Suite(suite) = &ast.items[0] else {
        panic!("a suite");
    };
    assert!(suite.needs.is_some());
    assert!(suite.params.is_empty());
}

#[test]
fn check_statements_take_plain_and_generated_arguments() {
    let ast = accepts_test(
        "test \"stage_thresholds\" {\n check StageFor ( 0i , Stage . NotDue ) ;\n check StageFor ( any 14i ..= 29i , Stage . Firm ) ;\n check StageLabel ( any Stage ) ;\n check TotalsAddUp ( any Array<Decimal> ) ;\n check Plain ;\n}",
    );
    let Item::Test(test) = &ast.items[0] else {
        panic!("a test");
    };
    let checks: Vec<_> = test
        .body
        .statements
        .iter()
        .map(|statement| match statement {
            TestStmt::Check(check) => check,
            other => panic!("a check, found {other:?}"),
        })
        .collect();
    assert!(matches!(checks[0].args[0], CheckArg::Value(_)));
    assert!(matches!(
        &checks[1].args[0],
        CheckArg::GeneratedRange { pattern } if matches!(pattern.kind, PatternKind::Range { .. })
    ));
    assert!(matches!(checks[2].args[0], CheckArg::GeneratedType(_)));
    assert!(matches!(checks[3].args[0], CheckArg::GeneratedType(_)));
    assert!(checks[4].args.is_empty());
}

#[test]
fn a_generated_argument_takes_a_decimal_range() {
    let ast = accepts_test(
        "test \"amounts\" {\n check Band ( any 0.00d ..= 99.99d ) ;\n check Floor ( any - ~5.0d .. ) ;\n}",
    );
    let Item::Test(test) = &ast.items[0] else {
        panic!("a test");
    };
    for statement in &test.body.statements {
        let TestStmt::Check(check) = statement else {
            panic!("a check");
        };
        assert!(matches!(
            &check.args[0],
            CheckArg::GeneratedRange { pattern } if matches!(pattern.kind, PatternKind::Range { .. })
        ));
    }
}

#[test]
fn a_check_in_a_nested_block_breaks_the_placement_rule() {
    rejects_as(
        "test \"stage_thresholds\" { with fake_clock ( now ) { check StageFor ( 0i ) ; } ; }",
        FileKind::Test,
        "host.test.check_placement",
    );
}

#[test]
fn a_semicolon_after_a_test_breaks_the_test_declaration_rule() {
    rejects_as(
        "test \"t\" { try Expect . equal ( a , b ) ; } ;",
        FileKind::Test,
        "lexical.end.test_declaration",
    );
    rejects_as(
        "suite S { } ;",
        FileKind::Test,
        "lexical.end.test_declaration",
    );
}

#[test]
fn test_words_are_ordinary_names_in_other_files() {
    let parsed = parse_as(
        "fn test ( check : Int ) -> Int { return check ; }",
        FileKind::Source,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.rules());
}

#[test]
fn a_test_declaration_in_a_source_file_breaks_the_form_rule() {
    rejects_as("test \"t\" { }", FileKind::Source, "host.test.form");
}

#[test]
fn test_words_are_reserved_names_in_test_files() {
    rejects_as(
        "fn test ( ) -> Unit { return ( ) ; }",
        FileKind::Test,
        "names.keyword.test_files",
    );
}

#[test]
fn a_test_file_also_holds_ordinary_declarations() {
    let ast = accepts_test("fn fake ( ) -> Unit { return ( ) ; }\ntest \"t\" { }");
    assert_eq!(ast.items.len(), 2);
}

#[test]
fn test_and_case_names_are_plain_strings_with_a_span() {
    let ast = accepts_test("suite S { \"case_one\" { check C ; } }\ntest \"named\" { check C ; }");
    let Item::Suite(suite) = &ast.items[0] else {
        panic!("a suite");
    };
    assert_eq!(suite.cases[0].name, "case_one");
    assert!(suite.cases[0].name_span.start < suite.cases[0].name_span.end);
    let Item::Test(test) = &ast.items[1] else {
        panic!("a test");
    };
    assert_eq!(test.name, "named");
}
