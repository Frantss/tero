use tero_ast::{Item, TypeBody, TypeExprKind};

use super::support::{accepts, parse_source, rejects};

fn only_type(source: &str) -> tero_ast::TypeDecl {
    let ast = accepts(source);
    match ast.items.into_iter().next() {
        Some(Item::Type(declaration)) => declaration,
        other => panic!("expected a type, found {other:?}"),
    }
}

#[test]
fn a_record_type_lists_fields() {
    let declaration = only_type("type Invoice = {\n id : InvoiceId ,\n amount : Decimal ,\n} ;");
    let Some(TypeBody::Record(fields)) = declaration.body else {
        panic!("a record");
    };
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[1].name.text, "amount");
}

#[test]
fn an_empty_record_type_is_a_tag() {
    let declaration = only_type("type Primary = { } ;");
    assert!(matches!(declaration.body, Some(TypeBody::Record(fields)) if fields.is_empty()));
}

#[test]
fn a_sum_type_lists_variants_with_and_without_fields() {
    let declaration =
        only_type("type Stage =\n | NotDue\n | Gentle\n | Final { sent_on : Date } ;");
    let Some(TypeBody::Sum(variants)) = declaration.body else {
        panic!("a sum");
    };
    assert_eq!(variants.len(), 3);
    assert!(variants[0].fields.is_none());
    assert_eq!(variants[2].fields.as_ref().expect("fields").len(), 1);
}

#[test]
fn a_brand_wraps_one_type() {
    let declaration = only_type("type InvoiceId = brand String ;");
    assert!(matches!(declaration.body, Some(TypeBody::Brand(_))));
    assert!(!declaration.opaque);
}

#[test]
fn an_opaque_record_and_an_opaque_brand_parse() {
    assert!(only_type("opaque type ValidInvoice = { id : InvoiceId } ;").opaque);
    assert!(only_type("opaque type InvoiceId = brand String ;").opaque);
}

#[test]
fn an_opaque_sum_type_is_undecided() {
    rejects(
        "opaque type Stage = | A | B ;",
        "types.opaque.sum undecided",
    );
}

#[test]
fn a_variant_with_empty_braces_is_undecided() {
    rejects(
        "type Stage = | Final { } ;",
        "types.sum.variant.empty undecided",
    );
}

#[test]
fn type_parameters_follow_the_name() {
    let declaration = only_type("type Page<T> = { items : Array<T> , next : Option<String> } ;");
    assert_eq!(declaration.params.len(), 1);
    let Some(TypeBody::Record(fields)) = declaration.body else {
        panic!("a record");
    };
    let TypeExprKind::Named { name, args } = &fields[0].ty.kind else {
        panic!("a named type");
    };
    assert_eq!(name.text, "Array");
    assert_eq!(args.len(), 1);
}

#[test]
fn a_function_type_has_parameters_and_a_result() {
    let declaration = only_type("type Rule = { applies : ( Invoice , Int ) => Bool } ;");
    let Some(TypeBody::Record(fields)) = declaration.body else {
        panic!("a record");
    };
    assert!(matches!(
        &fields[0].ty.kind,
        TypeExprKind::Function { params, .. } if params.len() == 2
    ));
}

#[test]
fn a_union_is_allowed_as_a_type_argument() {
    let declaration = only_type(
        "type PriceOutcome = { priced : Result<Decimal , SupplierFailure | TimedOut> } ;",
    );
    let Some(TypeBody::Record(fields)) = declaration.body else {
        panic!("a record");
    };
    let TypeExprKind::Named { args, .. } = &fields[0].ty.kind else {
        panic!("a named type");
    };
    assert!(matches!(&args[1].kind, TypeExprKind::Union(members) if members.len() == 2));
}

#[test]
fn a_union_outside_a_type_argument_breaks_the_where_rule() {
    rejects(
        "type OrderOutcome = { failure : SupplierFailure | StockFailure } ;",
        "failures.union.where",
    );
    rejects(
        "fn describe ( failure : MailFailure | StoreFailure ) -> Unit { return ( ) ; }",
        "failures.union.where",
    );
}

#[test]
fn a_type_alias_breaks_the_alias_rule() {
    rejects("type Money = Decimal ;", "types.alias.none");
}

#[test]
fn a_variant_used_as_a_type_breaks_the_notype_rule() {
    rejects(
        "fn sent_on ( stage : Stage . Final ) -> Date { return stage . sent_on ; }",
        "types.sum.variant.notype",
    );
}

#[test]
fn a_type_declaration_without_a_semicolon_breaks_the_declaration_end_rule() {
    rejects(
        "type InvoiceId = brand String",
        "lexical.end.semicolon_declaration",
    );
}

#[test]
fn type_arguments_after_a_space_break_the_angle_rule() {
    rejects(
        "fn f ( items : Array <T> ) -> Unit { return ( ) ; }",
        "lexical.token.angle",
    );
}

#[test]
fn a_type_declaration_in_a_source_file_needs_a_body() {
    let parsed = parse_source("type Money ;");
    assert_eq!(parsed.rules(), vec!["types.decl.form".to_string()]);
}

#[test]
fn a_keyword_as_a_field_name_is_undecided_in_a_declaration() {
    rejects(
        "type T = { match : Int } ;",
        "names.keyword.after_dot undecided",
    );
    rejects(
        "type T = | A { match : Int } ;",
        "names.keyword.after_dot undecided",
    );
}
