use tero_ast::{Binder, ExprKind, Item, Stmt};
use tero_base::FileKind;

use super::support::{accepts, accepts_as, parse_as, parse_source, rejects, rejects_as};

#[test]
fn an_empty_file_has_no_imports_and_no_items() {
    let ast = accepts("");
    assert!(ast.imports.is_empty());
    assert!(ast.items.is_empty());
}

#[test]
fn imports_list_names_and_aliases() {
    let ast = accepts(
        "from \"billing/invoices\" import { Invoice , InvoiceId } ;\nfrom \"@stripe/invoices\" import { Invoice as StripeInvoice } ;",
    );
    assert_eq!(ast.imports.len(), 2);
    assert_eq!(ast.imports[0].path, "billing/invoices");
    assert_eq!(ast.imports[0].items.len(), 2);
    let alias = ast.imports[1].items[0].alias.as_ref().expect("an alias");
    assert_eq!(alias.text, "StripeInvoice");
}

#[test]
fn an_import_after_a_declaration_breaks_the_import_rule() {
    rejects(
        "type Reminder = { invoice_id : InvoiceId } ;\nfrom \"billing/invoices\" import { InvoiceId } ;",
        "modules.import.top",
    );
}

#[test]
fn a_wildcard_import_breaks_the_by_name_rule() {
    rejects(
        "from \"billing/invoices\" import * ;",
        "modules.import.by_name",
    );
}

#[test]
fn a_member_import_breaks_the_member_rule() {
    rejects(
        "from \"billing/invoices\" import { Invoice . days_overdue } ;",
        "modules.import.member",
    );
}

#[test]
fn an_import_without_a_semicolon_breaks_the_declaration_end_rule() {
    rejects(
        "from \"billing/invoices\" import { Invoice }",
        "lexical.end.semicolon_declaration",
    );
}

#[test]
fn an_import_path_with_an_interpolation_breaks_the_plain_path_rule() {
    rejects(
        "from \"billing/{part}\" import { Invoice } ;",
        "modules.path.plain",
    );
}

#[test]
fn a_function_has_parameters_a_result_and_a_block() {
    let ast = accepts(
        "fn first<T> ( items : Array<T> , _ : Int ) -> Option<T> { return Array . get ( items , 0i ) ; }",
    );
    let Item::Function(function) = &ast.items[0] else {
        panic!("a function");
    };
    assert_eq!(function.name.text, "first");
    assert_eq!(function.type_params.len(), 1);
    assert_eq!(function.params.len(), 2);
    assert!(matches!(function.params[1].binder, Binder::Wildcard(_)));
    let body = function.body.as_ref().expect("a body");
    assert!(matches!(body.statements[0], Stmt::Return { .. }));
}

#[test]
fn a_function_in_a_type_namespace_keeps_its_namespace() {
    let parsed =
        parse_source("fn Invoice . days_overdue ( invoice : Invoice ) -> Int { return 1i ; }");
    assert!(parsed.diagnostics.is_empty());
    let function = parsed.only_function();
    assert_eq!(
        function.namespace.as_ref().expect("namespace").text,
        "Invoice"
    );
    assert_eq!(function.name.text, "days_overdue");
}

#[test]
fn a_namespace_may_hold_a_function_named_like_a_keyword() {
    let parsed = parse_source(
        "fn NonZero . from<T> ( value : T ) -> Option<NonZero<T>> { return Option . None ; }",
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.rules());
    assert_eq!(parsed.only_function().name.text, "from");
}

#[test]
fn signature_lines_come_before_the_function() {
    let parsed = parse_source(
        "needs BusinessZone , Clock , Mailer\nfails MailFailure\nfn remind ( ) -> Unit { return ( ) ; }",
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.rules());
    let lines = &parsed.only_function().lines;
    assert_eq!(lines.needs.as_ref().expect("needs").len(), 3);
    assert_eq!(lines.fails.as_ref().expect("fails").len(), 1);
}

#[test]
fn a_tagged_capability_is_a_name_with_a_tag() {
    let parsed = parse_source(
        "needs Db ~< Primary ~> , Db ~< Replica ~>\nfn compare ( ) -> Unit { return ( ) ; }",
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.rules());
    let needs = parsed.only_function().lines.needs.as_ref().expect("needs");
    assert_eq!(needs[0].tag.as_ref().expect("tag").text, "Primary");
    assert_eq!(needs[1].tag.as_ref().expect("tag").text, "Replica");
}

#[test]
fn a_fails_line_before_the_needs_line_breaks_the_position_rule() {
    rejects(
        "fails MailFailure\nneeds Mailer\nfn remind ( ) -> Unit { return ( ) ; }",
        "functions.lines.position",
    );
}

#[test]
fn a_union_in_a_fails_line_breaks_the_no_union_rule() {
    rejects(
        "fails MailFailure | StoreFailure\nfn deliver ( ) -> Unit { return ( ) ; }",
        "failures.fails.no_union",
    );
}

#[test]
fn a_function_without_a_result_type_breaks_the_annotation_rule() {
    rejects(
        "fn is_overdue ( invoice : Invoice ) { return 1i ; }",
        "functions.declaration.annotated",
    );
}

#[test]
fn a_parameter_without_a_type_breaks_the_annotation_rule() {
    rejects(
        "fn is_overdue ( invoice ) -> Bool { return true ; }",
        "functions.declaration.annotated",
    );
}

#[test]
fn a_default_parameter_breaks_the_required_rule() {
    rejects(
        "fn late ( invoice : Invoice , limit : Int = 30i ) -> Bool { return true ; }",
        "functions.parameter.required",
    );
}

#[test]
fn a_pattern_parameter_breaks_the_no_patterns_rule() {
    rejects(
        "fn summary ( Invoice { id , ... } : Invoice ) -> String { return \"x\" ; }",
        "functions.parameter.no_patterns",
    );
}

#[test]
fn a_semicolon_after_a_function_breaks_the_block_declaration_rule() {
    rejects(
        "fn answer ( ) -> Int { return 42i ; } ;",
        "lexical.end.block_declaration",
    );
}

#[test]
fn a_function_inside_a_block_breaks_the_nested_rule() {
    rejects(
        "fn outer ( ) -> Unit { fn inner ( ) -> Unit { return ( ) ; } }",
        "functions.declaration.nested",
    );
}

#[test]
fn a_constant_is_a_top_level_let() {
    let ast = accepts("let max_attempts = 3i ;\nlet retry_delay = Duration . seconds ( 5i ) ;");
    let [Item::Constant(first), Item::Constant(second)] = &ast.items[..] else {
        panic!("two constants");
    };
    assert_eq!(first.name.text, "max_attempts");
    assert!(matches!(second.value.kind, ExprKind::Call(_)));
}

#[test]
fn a_constant_without_a_semicolon_breaks_the_semicolon_rule() {
    rejects("let count = 42i", "lexical.end.semicolon");
}

#[test]
fn a_keyword_as_a_constant_name_breaks_the_reserved_rule() {
    rejects("let match = 1i ;", "names.keyword.reserved");
}

#[test]
fn a_typed_constant_breaks_the_let_notype_rule() {
    rejects("let count : Int = 1i ;", "bindings.let.notype");
}

#[test]
fn bodiless_declarations_exist_only_in_library_files() {
    let ast = accepts_as(
        "type Array<T> ;\nfn Int . abs ( value : Int ) -> Int ;\nhandler native_console ( ) -> Console ;",
        FileKind::Library,
    );
    assert_eq!(ast.items.len(), 3);
    let Item::Function(function) = &ast.items[1] else {
        panic!("a function");
    };
    assert!(function.body.is_none());
    rejects(
        "fn abs ( value : Int ) -> Int ;",
        "functions.declaration.form",
    );
    rejects("type Array<T> ;", "types.decl.form");
    rejects(
        "handler native_console ( ) -> Console ;",
        "capabilities.handler.form",
    );
}

#[test]
fn build_files_accept_project_and_module_as_function_names() {
    let project = accepts_as(
        "from \"@tero/build\" import { Project } ;\nfn project ( ) -> Project<Layer> { return Project { name : \"x\" , layers : [ Layer . App ] , packages : [ ] } ; }",
        FileKind::Project,
    );
    let Item::Function(function) = &project.items[0] else {
        panic!("a function");
    };
    assert_eq!(function.name.text, "project");
    let module = accepts_as(
        "fn module ( ) -> Module<Layer> { return Module { layer : Layer . Domain , uses : [ ] , exports : [ ] } ; }",
        FileKind::Module,
    );
    assert_eq!(module.items.len(), 1);
}

#[test]
fn project_and_module_are_ordinary_names_in_source_files() {
    let parsed = parse_source("fn project ( ) -> Unit { return ( ) ; }");
    assert!(parsed.diagnostics.is_empty());
    assert_eq!(parsed.only_function().name.text, "project");
}

#[test]
fn project_and_module_stay_reserved_names_in_build_files() {
    rejects_as(
        "let project = 1i ;",
        FileKind::Project,
        "names.keyword.build_files",
    );
}

#[test]
fn declarations_of_every_kind_parse_in_one_file() {
    let parsed = parse_as(
        "type A = { } ;\neffect E { op ( ) -> Unit ; }\nhandler h ( ) -> E { op ( ) { return ( ) ; } }\nfn f ( ) -> Unit { return ( ) ; }",
        FileKind::Source,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.rules());
    assert_eq!(parsed.ast.items.len(), 4);
    assert!(matches!(&parsed.ast.items[0], Item::Type(_)));
    assert!(matches!(&parsed.ast.items[1], Item::Effect(_)));
    assert!(matches!(&parsed.ast.items[2], Item::Handler(_)));
    assert!(matches!(&parsed.ast.items[3], Item::Function(_)));
}

#[test]
fn a_semicolon_after_a_signature_line_breaks_the_signature_lines_rule() {
    rejects(
        "needs Clock ;\nfn f ( ) -> Unit { return ( ) ; }",
        "lexical.end.signature_lines",
    );
    rejects(
        "fails MailFailure ;\nfn f ( ) -> Unit { return ( ) ; }",
        "lexical.end.signature_lines",
    );
}
