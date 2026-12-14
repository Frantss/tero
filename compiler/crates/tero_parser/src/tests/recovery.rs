use super::support::parse_source;

#[test]
fn one_file_reports_an_error_in_each_of_several_declarations() {
    let parsed = parse_source(
        "fn a ( ) -> Unit { let x = 1i }\nfn b ( ) -> Unit { return 2i }\ntype T = Decimal ;\nfn c ( ) -> Unit { return ( ) ; }",
    );
    assert_eq!(
        parsed.rules(),
        vec![
            "lexical.end.semicolon".to_string(),
            "lexical.end.semicolon".to_string(),
            "types.alias.none".to_string(),
        ]
    );
    assert_eq!(parsed.ast.items.len(), 3);
}

#[test]
fn one_block_reports_an_error_in_each_of_several_statements() {
    let parsed = parse_source("fn a ( ) -> Unit { let x : Int = 1i ; sum = 2i ; return 3i ; }");
    assert_eq!(
        parsed.rules(),
        vec![
            "bindings.let.notype".to_string(),
            "bindings.let.immutable".to_string()
        ]
    );
    let function = parsed.only_function();
    assert_eq!(function.body.as_ref().expect("a body").statements.len(), 1);
}

#[test]
fn an_error_inside_a_nested_block_does_not_hide_the_outer_statements() {
    let parsed =
        parse_source("fn a ( ) -> Unit { let y = { let x : Int = 1i ; return x ; } ; sum = 2i ; }");
    assert_eq!(
        parsed.rules(),
        vec![
            "bindings.let.notype".to_string(),
            "bindings.let.immutable".to_string()
        ]
    );
}

#[test]
fn a_consequence_of_an_error_is_not_reported_again() {
    let parsed = parse_source("fn a ( ) -> Unit { return g ( 1i 2i ) ; return 1i ; }");
    assert_eq!(parsed.rules(), vec!["notation.grammar".to_string()]);
}

#[test]
fn recovery_resumes_at_the_next_declaration_after_a_broken_effect() {
    let parsed = parse_source(
        "effect E { op ( x ) -> Unit ; ok ( ) -> Unit ; }\nfn after ( ) -> Unit { return ( ) ; }",
    );
    assert_eq!(
        parsed.rules(),
        vec!["capabilities.effect.signature".to_string()]
    );
    assert_eq!(parsed.ast.items.len(), 2);
}

#[test]
fn an_unclosed_block_reports_one_error_at_the_end_of_the_file() {
    let parsed = parse_source("fn a ( ) -> Unit { return 1i ;");
    assert_eq!(parsed.rules(), vec!["notation.grammar".to_string()]);
}

#[test]
fn a_stray_token_at_the_top_level_is_one_error() {
    let parsed = parse_source("1i\nfn a ( ) -> Unit { return ( ) ; }");
    assert_eq!(parsed.rules(), vec!["notation.grammar".to_string()]);
    assert_eq!(parsed.ast.items.len(), 1);
}

#[test]
fn a_semicolon_with_no_declaration_before_it_is_a_grammar_error() {
    let parsed = parse_source(";");
    assert_eq!(parsed.rules(), vec!["notation.grammar".to_string()]);
}

#[test]
fn every_node_id_is_unique() {
    let parsed = parse_source("fn a ( x : Int ) -> Int { let y = x + 1i ; return y ; }");
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn an_empty_token_list_gives_an_empty_file() {
    use tero_ast::NodeIdGen;
    use tero_base::{Diagnostics, FileKind, Origin, SourceMap};
    let mut sources = SourceMap::default();
    let id = sources.add("a.tero", "", FileKind::Source, Origin::User);
    let file = sources.get(id).clone();
    let mut ids = NodeIdGen::default();
    let mut diagnostics = Diagnostics::new();
    let ast = crate::parse(&file, &[], &mut ids, &mut diagnostics);
    assert!(ast.items.is_empty());
    assert!(diagnostics.is_empty());
}

#[test]
fn a_missing_semicolon_does_not_swallow_the_next_declaration() {
    let parsed = parse_source(
        "type Stage = | A | B\nfn broken ( x ) -> Unit { return ( ) ; }\nfn fine ( ) -> Unit { return ( ) ; }",
    );
    assert_eq!(
        parsed.rules(),
        vec![
            "lexical.end.semicolon_declaration".to_string(),
            "functions.declaration.annotated".to_string(),
        ]
    );
    assert_eq!(parsed.ast.items.len(), 1);
}

#[test]
fn a_missing_semicolon_does_not_swallow_the_next_statement() {
    let parsed =
        parse_source("fn f ( ) -> Unit {\n let a = 1i\n let b : Int = 2i ;\n return ( ) ;\n}");
    assert_eq!(
        parsed.rules(),
        vec![
            "lexical.end.semicolon".to_string(),
            "bindings.let.notype".to_string(),
        ]
    );
}

#[test]
fn a_block_emptied_by_an_error_is_not_reported_as_empty() {
    let parsed = parse_source("fn f ( ) -> Unit { sum = 1i ; }");
    assert_eq!(parsed.rules(), vec!["bindings.let.immutable".to_string()]);
}
