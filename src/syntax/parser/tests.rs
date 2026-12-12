use crate::source::FileId;
use crate::syntax::ast::{self, Item};
use crate::syntax::parse;

fn build_parser<'tokens>(source: &'tokens str, next: &'tokens mut u32) -> super::Parser<'tokens> {
    super::Parser {
        file: FileId(0),
        tokens: crate::syntax::lexer::tokenize(FileId(0), source).expect("tokens"),
        position: 0,
        next_node_id: next,
        braces_close_expression: false,
        fat_arrow_closes_expression: false,
        nesting: 0,
    }
}

fn parse_file(source: &str) -> ast::File {
    let mut next = 0;
    parse(FileId(0), source, &mut next).unwrap_or_else(|diagnostics| panic!("{diagnostics:?}"))
}

fn parse_failure(source: &str) -> String {
    let mut next = 0;
    parse(FileId(0), source, &mut next)
        .expect_err("expected a parse error")
        .first()
        .expect("a diagnostic")
        .message
        .clone()
}

fn expression(source: &str) -> ast::Expression {
    let mut next = 0;
    let mut parser = build_parser(source, &mut next);
    parser
        .parse_expression()
        .unwrap_or_else(|diagnostic| panic!("{}", diagnostic.message))
}

fn expression_failure(source: &str) -> String {
    let mut next = 0;
    let mut parser = build_parser(source, &mut next);
    parser
        .parse_expression()
        .expect_err("expected a parse error")
        .message
}

fn pattern(source: &str) -> ast::Pattern {
    let mut next = 0;
    let mut parser = build_parser(source, &mut next);
    parser
        .parse_pattern()
        .unwrap_or_else(|diagnostic| panic!("{}", diagnostic.message))
}

fn pattern_failure(source: &str) -> String {
    let mut next = 0;
    let mut parser = build_parser(source, &mut next);
    parser
        .parse_pattern()
        .expect_err("expected a parse error")
        .message
}

fn type_expression(source: &str) -> ast::TypeExpression {
    let mut next = 0;
    let mut parser = build_parser(source, &mut next);
    parser
        .parse_type()
        .unwrap_or_else(|diagnostic| panic!("{}", diagnostic.message))
}

fn function(file: &ast::File, index: usize) -> &ast::FunctionDeclaration {
    file.items
        .iter()
        .filter_map(|item| match item {
            Item::Function(function) => Some(function),
            _ => None,
        })
        .nth(index)
        .expect("a function")
}

fn first_statement(block: &ast::Block) -> &ast::Statement {
    block.statements.first().expect("a statement")
}

#[test]
fn parses_imports_layers_and_exports() {
    let file = parse_file(
        r#"from "std/core" import { Int, Decimal, sort as sort, Duration };
from "/billing" import { load };
layer domain;
layers [domain, services, adapters, app];
export { load, Invoice, Duration.seconds, Array.sort };
"#,
    );
    assert_eq!(file.items.len(), 5);
    let Item::Import(first) = &file.items[0] else {
        panic!("an import")
    };
    assert_eq!(first.path, "std/core");
    assert_eq!(first.names.len(), 4);
    assert_eq!(first.names[2].name.name, "sort");
    assert_eq!(
        first.names[2]
            .alias
            .as_ref()
            .map(|alias| alias.name.as_str()),
        Some("sort")
    );
    let Item::Layer(layer) = &file.items[2] else {
        panic!("a layer")
    };
    assert_eq!(layer.name.name, "domain");
    let Item::Layers(layers) = &file.items[3] else {
        panic!("layers")
    };
    assert_eq!(layers.names.len(), 4);
    let Item::Export(export) = &file.items[4] else {
        panic!("an export")
    };
    assert_eq!(
        export.names[2]
            .namespace
            .as_ref()
            .map(|name| name.name.as_str()),
        Some("Duration")
    );
    assert_eq!(export.names[2].name.name, "seconds");
}

#[test]
fn parses_type_declarations() {
    let file = parse_file(
        r#"type Invoice = { id: InvoiceId, total: Decimal };
type InvoiceId = String;
type Box<T: Printable, U: { name: String }> = { value: T };
type ApiError =
  | NotFound { id: InvoiceId }
  | Rejected(Timeline)
  | Paid;
"#,
    );
    let Item::Type(invoice) = &file.items[0] else {
        panic!("a type")
    };
    assert!(
        matches!(invoice.definition, ast::TypeDefinition::Record(ref fields) if fields.len() == 2)
    );
    let Item::Type(brand) = &file.items[1] else {
        panic!("a brand")
    };
    assert!(matches!(brand.definition, ast::TypeDefinition::Brand(_)));
    let Item::Type(boxed) = &file.items[2] else {
        panic!("a type")
    };
    assert_eq!(boxed.type_parameters.len(), 2);
    assert!(matches!(
        boxed.type_parameters[1].constraint,
        Some(ast::ConstraintExpression::Shape(_))
    ));
    let Item::Type(error) = &file.items[3] else {
        panic!("a sum")
    };
    let ast::TypeDefinition::Sum(variants) = &error.definition else {
        panic!("a sum")
    };
    assert_eq!(variants.len(), 3);
    assert!(matches!(
        variants[1].payload,
        ast::VariantPayload::Positional(_)
    ));
    assert!(matches!(variants[2].payload, ast::VariantPayload::None));
}

#[test]
fn parses_type_aliases() {
    let file = parse_file(
        r#"type alias AppEffects = [Http, Db<Primary>, Log, Clock];
type alias RouteHandler = (Request) needs [Http, AppEffects] -> Response;
type alias Pure = (Int, Int) -> Int;
"#,
    );
    let Item::TypeAlias(effects) = &file.items[0] else {
        panic!("an alias")
    };
    assert!(matches!(effects.target, ast::AliasTarget::Effects(ref effects) if effects.len() == 4));
    let Item::TypeAlias(handler) = &file.items[1] else {
        panic!("an alias")
    };
    let ast::AliasTarget::Function(function) = &handler.target else {
        panic!("a function type")
    };
    assert!(function.needs.is_some());
    assert_eq!(function.parameters.len(), 1);
}

#[test]
fn parses_effect_declarations() {
    let file = parse_file(
        r#"effect Db<Target> {
  invoices_for(customer: CustomerId) -> Array<Invoice>;
}
effect Task {
  all<T, E, R: Effects>(actions: Array<() needs [Fail<E>, R] -> T>) needs [Fail<E>, R] -> Array<T>;
}
"#,
    );
    let Item::Effect(db) = &file.items[0] else {
        panic!("an effect")
    };
    assert_eq!(db.type_parameters.len(), 1);
    assert_eq!(db.operations.len(), 1);
    let Item::Effect(task) = &file.items[1] else {
        panic!("an effect")
    };
    let operation = &task.operations[0];
    assert_eq!(operation.type_parameters.len(), 3);
    assert!(operation.needs.is_some());
}

#[test]
fn parses_function_declarations() {
    let file = parse_file(
        r#"fn add(a: Int, b: Int) -> Int { return a + b; }
fn Duration.seconds(count: Int) -> Duration { return Duration { milliseconds: count * 1000i }; }
fn Array.map<T, U, R: Effects>(items: Array<T>, transform: (T) needs [R] -> U) needs [R] -> Array<U>;
"#,
    );
    assert_eq!(file.items.len(), 3);
    let add = function(&file, 0);
    assert!(add.name.namespace.is_none());
    assert!(add.body.is_some());
    let seconds = function(&file, 1);
    assert_eq!(
        seconds
            .name
            .namespace
            .as_ref()
            .map(|name| name.name.as_str()),
        Some("Duration")
    );
    assert_eq!(seconds.name.name.name, "seconds");
    let map = function(&file, 2);
    assert!(map.body.is_none());
    assert!(map.needs.is_some());
}

#[test]
fn parses_handler_declarations() {
    let file = parse_file(
        r#"handler quiet_log() -> Log { write(line) {} }
handler sqlite_db(path: String) needs [Sqlite] -> Db<Primary> {
  let connection = Sqlite.open(path);
  invoices_for(customer) { return Sqlite.query(connection, "select", customer); }
  finally() { Sqlite.close(connection); }
}
handler native_http() -> Http;
"#,
    );
    let Item::Handler(quiet) = &file.items[0] else {
        panic!("a handler")
    };
    let body = quiet.body.as_ref().expect("a body");
    assert_eq!(body.operations.len(), 1);
    let Item::Handler(sqlite) = &file.items[1] else {
        panic!("a handler")
    };
    let body = sqlite.body.as_ref().expect("a body");
    assert_eq!(body.setup.len(), 1);
    assert_eq!(body.operations.len(), 1);
    assert!(body.finally.is_some());
    let Item::Handler(native) = &file.items[2] else {
        panic!("a handler")
    };
    assert!(native.body.is_none());
}

#[test]
fn parses_handler_groups() {
    let file = parse_file(
        r#"handlers production(database: String) {
  native_clock(),
  native_fs(),
  sqlite_db(database),
}
"#,
    );
    let Item::HandlerGroup(group) = &file.items[0] else {
        panic!("a group")
    };
    assert_eq!(group.handlers.len(), 3);
    assert_eq!(group.handlers[2].arguments.len(), 1);
}

#[test]
fn parses_machine_declarations() {
    let file = parse_file(
        r#"machine counter() -> Machine<Int, CountEvent> {
  initial() { return 0i; }
  transition(count, event) { return match event { Increment => count + 1i, }; }
}
machine spawned() needs [Task] -> Machine<Int, CountEvent> {
  initial() { return 0i; }
  transition(count, event) { return count; }
}
"#,
    );
    let Item::Machine(counter) = &file.items[0] else {
        panic!("a machine")
    };
    assert_eq!(counter.initial.name.name, "initial");
    assert_eq!(counter.transition.name.name, "transition");
    assert_eq!(counter.transition.parameters.len(), 2);
    assert!(counter.needs.is_none());
    let Item::Machine(spawned) = &file.items[1] else {
        panic!("a machine")
    };
    assert!(spawned.needs.is_some());
}

#[test]
fn parses_statements() {
    let file = parse_file(
        r#"fn sync_report(customer_id: CustomerId) needs [Http, Db, Fail<ApiError>] -> String {
  let { user, orders }: TaskResult = Task.join({ user: () => load_user(customer_id), });
  with fixed_clock(now());
  let outcome = with fail_to_result<DbError>() {
    let count = sync(customer_id);
    return Ok(count);
  };
  return match outcome {
    Ok(total) => "synced {total} invoices",
    Err(error) => "database failed: {error}",
  };
}
"#,
    );
    let block = function(&file, 0).body.as_ref().expect("a body");
    assert_eq!(block.statements.len(), 4);
    assert!(
        matches!(first_statement(block), ast::Statement::Let(statement) if statement.annotation.is_some())
    );
    let ast::Statement::With(with) = &block.statements[1] else {
        panic!("a with line")
    };
    assert_eq!(with.handler.handler.name, "fixed_clock");
    let ast::Statement::Let(outcome) = &block.statements[2] else {
        panic!("a let")
    };
    assert!(matches!(
        outcome.value.kind,
        ast::ExpressionKind::With { .. }
    ));
    assert!(matches!(block.statements[3], ast::Statement::Return(_)));
}

#[test]
fn parses_every_primary_expression() {
    let cases = [
        "1i",
        "3.14f",
        "12.50d",
        "\"a{b.c}\"",
        "true",
        "false",
        "()",
        "name",
        "Name",
        "Some(value)",
        "NotFound { id }",
        "Array.sum",
        "Array.map(items)",
        "Http<Primary>.get(url)",
        "{ id, total: 1i, ...invoice }",
        "{}",
        "[1i, 2i, ...rest]",
        "#{\"usd\": 1.00d, ...rates}",
        "#[1i, ...seen]",
        "x => x",
        "() => 1i",
        "(a, b) => a",
        "({ total, ... }) => total",
        "match x { A => 1i, }",
        "with a(), b() { work(); }",
        "abort(Err(error))",
        "state then () => work()",
    ];
    for source in cases {
        expression(source);
    }
}

#[test]
fn parses_operator_precedence() {
    let expr = expression("1i + 2i * 3i");
    let ast::ExpressionKind::Binary {
        operator,
        left,
        right,
    } = expr.kind
    else {
        panic!("a binary expression")
    };
    assert_eq!(operator, ast::BinaryOperator::Add);
    assert!(matches!(left.kind, ast::ExpressionKind::Integer(_)));
    assert!(matches!(
        right.kind,
        ast::ExpressionKind::Binary {
            operator: ast::BinaryOperator::Multiply,
            ..
        }
    ));

    let expr = expression("!a && b");
    let ast::ExpressionKind::Binary { operator, left, .. } = expr.kind else {
        panic!("a binary expression")
    };
    assert_eq!(operator, ast::BinaryOperator::And);
    assert!(matches!(
        left.kind,
        ast::ExpressionKind::Unary {
            operator: ast::UnaryOperator::Not,
            ..
        }
    ));
}

#[test]
fn parses_pipes_and_then() {
    let expr = expression("ids |> Array.map(load) |> Array.sum()");
    let ast::ExpressionKind::Pipe { steps, .. } = expr.kind else {
        panic!("a pipe")
    };
    assert_eq!(steps.len(), 2);
    assert!(matches!(steps[0].callee, ast::Callee::Qualified { .. }));

    let expr = expression("Loading { query } then () => fetch_results(query)");
    let ast::ExpressionKind::Then { state, action } = expr.kind else {
        panic!("a then expression")
    };
    assert!(matches!(state.kind, ast::ExpressionKind::Record { ref name, .. } if name.is_some()));
    assert!(matches!(action.kind, ast::ExpressionKind::Lambda(_)));
}

#[test]
fn parses_record_puns_and_spreads() {
    let expr = expression("{ id, total: 1i, ...invoice }");
    let ast::ExpressionKind::Record { name, fields } = expr.kind else {
        panic!("a record")
    };
    assert!(name.is_none());
    assert_eq!(fields.len(), 3);
    let ast::FieldInitializer::Field { name, value } = &fields[0] else {
        panic!("a field")
    };
    assert_eq!(name.name, "id");
    assert!(matches!(value.kind, ast::ExpressionKind::Name(_)));
    assert!(matches!(fields[2], ast::FieldInitializer::Spread(_)));
}

#[test]
fn desugars_field_puns_with_fresh_ids() {
    let expr = expression("{ id }");
    let ast::ExpressionKind::Record { fields, .. } = &expr.kind else {
        panic!("a record")
    };
    let ast::FieldInitializer::Field { value, .. } = &fields[0] else {
        panic!("a field")
    };
    assert!(matches!(value.kind, ast::ExpressionKind::Name(_)));
    assert_ne!(value.id, expr.id);

    let item = pattern("Invoice { id, ... }");
    let ast::PatternKind::Constructor {
        payload: ast::PatternPayload::Fields { fields, .. },
        ..
    } = &item.kind
    else {
        panic!("a constructor pattern")
    };
    assert!(matches!(
        fields[0].pattern.kind,
        ast::PatternKind::Binding(_)
    ));
    assert_ne!(fields[0].pattern.id, item.id);
}

#[test]
fn desugars_interpolation_paths() {
    let expr = expression("\"a{b.c}d\"");
    let ast::ExpressionKind::String(parts) = expr.kind else {
        panic!("a string")
    };
    assert_eq!(parts.len(), 3);
    let ast::StringPart::Interpolation(value) = &parts[1] else {
        panic!("an interpolation")
    };
    let ast::ExpressionKind::Field { record, field } = &value.kind else {
        panic!("a field")
    };
    assert_eq!(field.name, "c");
    assert!(matches!(record.kind, ast::ExpressionKind::Name(_)));
}

#[test]
fn drops_number_underscores_and_suffixes() {
    let ast::ExpressionKind::Integer(text) = expression("1_000_000i").kind else {
        panic!("an int")
    };
    assert_eq!(text, "1000000");
    let ast::ExpressionKind::Decimal(text) = expression("12.50d").kind else {
        panic!("a decimal")
    };
    assert_eq!(text, "12.50");
    let ast::ExpressionKind::Float(text) = expression("1e+9f").kind else {
        panic!("a float")
    };
    assert_eq!(text, "1e+9");
}

#[test]
fn parses_every_pattern_form() {
    let cases = [
        "_",
        "x",
        "-1i",
        "-1.5d",
        "\"text\"",
        "true",
        "false",
        "()",
        "None",
        "Some(x)",
        "NotFound { id, ... }",
        "Invoice { id: InvoiceId(text), ... }",
        "{ name, ... }",
        "[]",
        "[first, ...rest]",
        "[_, ...]",
        "[...rest]",
    ];
    for source in cases {
        pattern(source);
    }
}

#[test]
fn keeps_negative_number_text_in_patterns() {
    let item = pattern("-42i");
    assert!(matches!(item.kind, ast::PatternKind::Integer(ref text) if text == "-42"));
    let item = pattern("-1.25d");
    assert!(matches!(item.kind, ast::PatternKind::Decimal(ref text) if text == "-1.25"));
}

#[test]
fn folds_a_prefix_minus_into_a_number_literal() {
    let ast::ExpressionKind::Integer(text) = expression("-42i").kind else {
        panic!("an int")
    };
    assert_eq!(text, "-42");
    let ast::ExpressionKind::Float(text) = expression("-0.5f").kind else {
        panic!("a float")
    };
    assert_eq!(text, "-0.5");
    let ast::ExpressionKind::Decimal(text) = expression("-1.25d").kind else {
        panic!("a decimal")
    };
    assert_eq!(text, "-1.25");
    assert!(matches!(
        expression("-value").kind,
        ast::ExpressionKind::Unary {
            operator: ast::UnaryOperator::Negate,
            ..
        }
    ));
}

#[test]
fn rejects_a_block_body_that_looks_like_a_record() {
    assert_eq!(
        expression_failure("value => { total: value }"),
        "a body that starts with `{` is a block; write `x => { return { total: x }; }`"
    );
    assert_eq!(
        expression_failure("value => ({ total: value })"),
        "a body that starts with `{` is a block; write `x => { return { total: x }; }`"
    );
}

#[test]
fn rejects_map_and_set_patterns_with_their_replacement() {
    assert_eq!(
        pattern_failure("#{\"a\": value}"),
        "maps aren't destructured; read a key with `Map.get`"
    );
    assert_eq!(
        pattern_failure("#[value]"),
        "sets aren't destructured; use `Set.has` or `Set.to_array`"
    );
}

#[test]
fn rejects_an_imported_namespace_function_by_name() {
    let source = "from \"std/core\" import { Unit, Array.map };";
    let mut next = 0;
    let diagnostics = parse(FileId(0), source, &mut next).expect_err("a parse error");
    assert_eq!(
        diagnostics[0].message,
        "import the type `Array`; its namespace comes with it"
    );
}

#[test]
fn rejects_an_expression_that_nests_too_deeply() {
    let source = format!("{}1i{}", "(".repeat(600), ")".repeat(600));
    assert_eq!(
        expression_failure(&source),
        "this expression nests too deeply"
    );
}

#[test]
fn parses_array_pattern_rests() {
    let item = pattern("[first, ...rest]");
    let ast::PatternKind::Array { items, rest } = item.kind else {
        panic!("an array pattern")
    };
    assert_eq!(items.len(), 1);
    assert!(matches!(rest, Some(ast::ArrayRest::Bind(_))));

    let item = pattern("[_, ...]");
    let ast::PatternKind::Array { rest, .. } = item.kind else {
        panic!("an array pattern")
    };
    assert!(matches!(rest, Some(ast::ArrayRest::Ignore)));
}

#[test]
fn parses_multi_value_matches_with_guards() {
    let expr = expression(
        "match state, event { Loading { query }, FetchSucceeded { items } => Results { query, items }, _ => state, }",
    );
    let ast::ExpressionKind::Match { scrutinees, arms } = expr.kind else {
        panic!("a match")
    };
    assert_eq!(scrutinees.len(), 2);
    assert_eq!(arms.len(), 2);
    assert_eq!(arms[0].patterns.len(), 2);

    let expr =
        expression("match plan { Enterprise { seats, ... } when seats > 500i => seats, _ => 0i, }");
    let ast::ExpressionKind::Match { arms, .. } = expr.kind else {
        panic!("a match")
    };
    assert!(arms[0].guard.is_some());
}

#[test]
fn parses_type_expressions() {
    let ty = type_expression("Array<Invoice>");
    assert!(
        matches!(ty.kind, ast::TypeExpressionKind::Named { ref arguments, .. } if arguments.len() == 1)
    );
    let ty = type_expression("() needs [Fail<E>, R] -> T");
    assert!(matches!(ty.kind, ast::TypeExpressionKind::Function(_)));
    let ty = type_expression("Spawn<[Db, Log]>");
    let ast::TypeExpressionKind::Named { arguments, .. } = ty.kind else {
        panic!("a named type")
    };
    assert!(matches!(
        arguments[0],
        ast::TypeArgumentExpression::Effects(_, _)
    ));
}

#[test]
fn reports_missing_statement_semicolon() {
    assert!(
        parse_failure("fn f() -> Unit { let x = 1i }")
            .starts_with("expected `;` after this statement")
    );
}

#[test]
fn reports_missing_declaration_semicolon() {
    assert!(
        parse_failure("type Invoice = { id: Int }")
            .starts_with("expected `;` after this declaration")
    );
}

#[test]
fn reports_missing_match_arm_comma() {
    assert_eq!(
        expression_failure("match x { A => 1i }"),
        "expected `,` after this match arm"
    );
}

#[test]
fn reports_return_that_is_not_last() {
    assert_eq!(
        parse_failure("fn f() -> Unit { return 1i; let x = 1i; }"),
        "`return` must be the last statement of its block"
    );
}

#[test]
fn reports_empty_needs() {
    assert_eq!(
        parse_failure("fn f() needs [] -> Unit { }"),
        "a function without effects leaves out `needs`"
    );
}

#[test]
fn reports_triple_equals() {
    assert_eq!(
        parse_failure("fn f() -> Unit { let x = a === b; }"),
        "Tero has no `===`; use `==`, which compares by value"
    );
}

#[test]
fn reports_chained_comparison() {
    assert_eq!(
        parse_failure("fn f() -> Unit { let x = a < b < c; }"),
        "comparisons can't be chained; write `a < b && b < c`"
    );
}

#[test]
fn reports_mixed_logic_without_parentheses() {
    assert_eq!(
        parse_failure("fn f() -> Unit { let x = a || b && c; }"),
        "`&&` and `||` can't be mixed without parentheses"
    );
}

#[test]
fn reports_pipe_step_without_parentheses() {
    assert_eq!(
        parse_failure("fn f() -> Unit { let x = ids |> Array.sum; }"),
        "every pipe step has parentheses: `|> Array.sum()`"
    );
}

#[test]
fn reports_single_parameter_lambda_in_parentheses() {
    assert_eq!(
        parse_failure("fn f() -> Unit { let g = (x) => x; }"),
        "write a single parameter without parentheses: `x => ...`"
    );
}

#[test]
fn reports_line_form_with_many_handlers() {
    assert_eq!(
        parse_failure("fn f() -> Unit { with a(), b(); }"),
        "the line form of `with` holds one handler; write one `with` line for each"
    );
}

#[test]
fn reports_bare_block() {
    assert_eq!(
        parse_failure("fn f() -> Unit { { let x = 1i; } }"),
        "a bare block is not a value; use `with h() { ... }` to limit a handler"
    );
}

#[test]
fn reports_float_pattern() {
    assert_eq!(
        pattern_failure("1.5f"),
        "Float values can't be matched as literals; compare them with `<` or `==`"
    );
    assert_eq!(
        pattern_failure("-1.5f"),
        "Float values can't be matched as literals; compare them with `<` or `==`"
    );
}

#[test]
fn reports_interpolation_in_string_pattern() {
    assert_eq!(
        pattern_failure("\"a{value}\""),
        "a string pattern can't interpolate"
    );
}

#[test]
fn reports_handler_body_order() {
    assert_eq!(
        parse_failure("handler h() -> H { op() {} let x = 1i; }"),
        "a handler lists its `let` lines first, then its operations, then `finally`"
    );
    assert_eq!(
        parse_failure("handler h() -> H { finally() {} let x = 1i; }"),
        "a handler lists its `let` lines first, then its operations, then `finally`"
    );
}

#[test]
fn reports_machine_operation_count() {
    assert_eq!(
        parse_failure("machine m() -> Machine<Int, Int> { initial() { return 0i; } }"),
        "a machine has exactly two operations: initial() and transition(state, event)"
    );
}

#[test]
fn reports_generic_expected_token() {
    assert_eq!(
        parse_failure("fn f() -> Unit { let x = ; }"),
        "expected an expression, found `;`"
    );
}

#[test]
fn allocates_unique_node_ids_from_the_shared_counter() {
    let mut next = 0;
    let file = parse(
        FileId(0),
        "fn f() -> Unit { let x = { id: 1i }; }",
        &mut next,
    )
    .expect("parse");
    let declaration = function(&file, 0);
    let block = declaration.body.as_ref().expect("a body");
    let ast::Statement::Let(statement) = first_statement(block) else {
        panic!("a let")
    };
    let ast::ExpressionKind::Record { fields, .. } = &statement.value.kind else {
        panic!("a record")
    };
    let ast::FieldInitializer::Field { value, .. } = &fields[0] else {
        panic!("a field")
    };
    let ids = [
        declaration.id,
        block.id,
        statement.id,
        statement.pattern.id,
        statement.value.id,
        value.id,
    ];
    let unique: std::collections::HashSet<_> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len());
    assert_eq!(next, 6);

    let boundary = next;
    let second = parse(FileId(1), "fn g() -> Unit { }", &mut next).expect("parse");
    let second_function = function(&second, 0);
    assert!(second_function.id.0 >= boundary);
    assert!(second.items.iter().all(|item| match item {
        Item::Function(declaration) => declaration.id.0 >= boundary,
        _ => true,
    }));
}

#[test]
fn carries_the_file_in_every_span() {
    let mut next = 0;
    let file = parse(FileId(4), "fn f() -> Unit { let x = 1i; }", &mut next).expect("parse");
    assert_eq!(file.span.file, FileId(4));
    let function = function(&file, 0);
    assert_eq!(function.span.file, FileId(4));
    assert_eq!(function.body.as_ref().expect("a body").span.file, FileId(4));
}

#[test]
fn parses_every_library_file() {
    for (path, text) in crate::project::LIBRARY {
        let mut next = 0;
        parse(FileId(0), text, &mut next)
            .unwrap_or_else(|diagnostics| panic!("{path}: {diagnostics:?}"));
    }
}

#[test]
fn parses_the_spec_search_and_pool_machines() {
    parse_file(
        r#"from "std/core" import { Array, Bool, Decimal, Int, Ok, Err, Option, Some, None, Result, String, Unit, Fail, attempt };
from "std/task" import { Task };
from "std/machine" import { Machine };
from "std/time" import { Clock, Duration, Instant };

type Item = { id: Int };
type ApiError = | NotFound { id: Int };

type Search =
  | Idle
  | Loading { query: String }
  | Results { query: String, items: Array<Item> }
  | Failed { query: String, error: ApiError };

type SearchEvent =
  | Typed { query: String }
  | FetchSucceeded { items: Array<Item> }
  | FetchFailed { error: ApiError }
  | RetryDue;

machine search() needs [Task, Http, Clock, Log] -> Machine<Search, SearchEvent> {
  initial() { return Idle; }

  transition(state, event) {
    return match state, event {
      Loading { query: current }, Typed { query } when current == query => state,
      _, Typed { query } => {
        Log.write("searching {query}");
        return Loading { query } then () => fetch_results(query);
      },
      Loading { query }, FetchSucceeded { items } => Results { query, items },
      Loading { query }, FetchFailed { error } => Failed { query, error } then () => retry_after(5i),
      Failed { query, ... }, RetryDue => Loading { query } then () => fetch_results(query),
      _, _ => state,
    };
  }
}

fn fetch_results(query: String) needs [Http] -> SearchEvent {
  let outcome = attempt(() => search_items(query));
  return match outcome {
    Ok(items) => FetchSucceeded { items },
    Err(error) => FetchFailed { error },
  };
}

fn retry_after(seconds: Int) needs [Clock] -> SearchEvent {
  let pause = Duration.seconds(seconds);
  Clock.sleep(pause);
  return RetryDue;
}

fn on_input(text: String) needs [Machine<Search, SearchEvent>] -> Unit {
  let _ = Machine.send(Typed { query: text });
}

type Pool =
  | Open { free: Int }
  | Refused { free: Int };

type SlotEvent =
  | Take
  | Give;

machine slots(size: Int) -> Machine<Pool, SlotEvent> {
  initial() { return Open { free: size }; }

  transition(state, event) {
    return match state, event {
      Open { free }, Take when free > 0i => Open { free: free - 1i },
      Open { free }, Take => Refused { free },
      Refused { free }, Take => Refused { free },
      Open { free }, Give => Open { free: free + 1i },
      Refused { free }, Give => Open { free: free + 1i },
    };
  }
}

fn call_api(url: String) needs [Machine<Pool, SlotEvent>, Http, Fail<Busy>] -> Response {
  let state = Machine.send(Take);
  return match state {
    Refused { ... } => Fail.fail(Busy),
    Open { ... } => {
      let response = Http.get(url);
      let _ = Machine.send(Give);
      return response;
    },
  };
}
"#,
    );
}

#[test]
fn parses_the_spec_handlers() {
    parse_file(
        r#"effect Clock {
  now() -> Instant;
  sleep(duration: Duration) -> Unit;
}

effect Http {
  get(url: String) -> Response;
  post(url: String, body: String) -> Response;
}

handler quiet_log() -> Log {
  write(line) {}
}

handler fixed_clock(at: Instant) -> Clock {
  now() { return at; }
  sleep(duration) {}
}

handler retrying_http(pause: Duration) needs [Http, Clock, Log] -> Http {
  get(url) { return Http.get(url); }
  post(url, body) {
    let first = Http.post(url, body);
    return match first.status {
      503i => {
        Log.write("retrying {url}");
        Clock.sleep(pause);
        return Http.post(url, body);
      },
      _ => first,
    };
  }
}

handler sqlite_db(path: String) needs [Sqlite] -> Db {
  let connection = Sqlite.open(path);

  invoices_for(customer) {
    return Sqlite.query(connection, "select * from invoices where customer = ?", customer);
  }

  finally() {
    Sqlite.close(connection);
  }
}

handlers production(database: String) {
  native_clock(),
  native_fs(),
  sqlite_db(database),
  print_log(),
}

fn main() -> Unit {
  with production("billing.db");
  run_sync();
}
"#,
    );
}

#[test]
fn parses_the_spec_programs() {
    parse_file(
        r#"from "std/core" import { Array, Bool, Decimal, Fail, Int, Ok, Err, Option, Some, None, Result, String, Unit, attempt };
from "std/task" import { Task, native_tasks, spawn_scope };
from "std/machine" import { Machine };
from "std/time" import { Duration, Instant };
from "std/order" import { Descending };
from "host/http" import { Http, native_http };

type Invoice = { id: InvoiceId, customer: CustomerId, total: Decimal, paid: Bool, days_overdue: Int };
type InvoiceId = String;
type CustomerId = String;
type ApiError = | NotFound { id: InvoiceId } | Rejected { invoice_id: InvoiceId, reason: String };
type Installments = { regular: Decimal, last: Decimal };
type Plan = | Free | Team { seats: Int } | Enterprise { seats: Int };
type Money = { cents: Int };

effect Log { write(line: String) -> Unit; }
effect Db { invoices_for(customer: CustomerId) -> Array<Invoice>; }
effect Sqlite { open(path: String) -> Connection; close(connection: Connection) -> Unit; }
effect Fail<E> { fail(error: E) -> Never; }
effect Migrations { start(id: MigrationId) -> Unit; }
effect Generator<T> { yield(value: T) -> Unit; }
effect Feed<T> { next() -> Step<T>; }
effect Spawn<R: Effects> { start(job: () needs [R] -> Unit) -> Unit; }

fn amount_due(invoice: Invoice) -> Decimal {
  let fee = match invoice.days_overdue > 30i {
    true => {
      let base = invoice.total * 0.02d;
      return base + 5.00d;
    },
    false => 0.00d,
  };
  return invoice.total + fee;
}

fn report(invoice: Invoice) needs [Log] -> Unit {
  let due = amount_due(invoice);
  Log.write("invoice {invoice.id} owes {due}");
}

fn split_in_three(amount: Decimal) -> Installments {
  let exact = amount / 3.00d;
  let regular = Decimal.round_down(exact, 2i);
  let first_two = regular * 2.00d;
  let last = amount - first_two;
  return Installments { regular, last };
}

fn late_fee(balance: Decimal, days_overdue: Int, disputed: Bool) -> Decimal {
  let late = days_overdue >= 30i;
  return match late && !disputed {
    true => balance * 0.02d,
    false => 0.00d,
  };
}

fn price(plan: Plan) -> Money {
  return match plan {
    Free => Money.zero,
    Team { seats } => Money.usd(12i) * seats,
    Enterprise { seats, ... } when seats > 500i => Money.usd(9i) * seats,
    Enterprise { seats, ... } => Money.usd(10i) * seats,
  };
}

fn greeting(hour: Int) -> String {
  return match hour < 12i {
    true => "Good morning",
    false => "Good afternoon",
  };
}

fn count(items: Array<Item>) -> Int {
  return match items {
    [] => 0i,
    [_, ...rest] => 1i + count(rest),
  };
}

fn load(id: InvoiceId) needs [Http, Fail<ApiError>] -> Invoice {
  let response = Http.get("/invoices/{id}");
  return match response.status {
    404i => Fail.fail(NotFound { id }),
    _ => decode_invoice(response.body),
  };
}

fn try_load(id: InvoiceId) needs [Http] -> Result<Invoice, ApiError> {
  with fail_to_result<ApiError>();
  let invoice = load(id);
  return Ok(invoice);
}

fn sync_report(customer_id: CustomerId) needs [Http, Db, Fail<ApiError>] -> String {
  let outcome = with fail_to_result<DbError>() {
    let count = sync(customer_id);
    return Ok(count);
  };
  return match outcome {
    Ok(total) => "synced {total} invoices",
    Err(error) => "database failed: {error}",
  };
}

fn new_year_report() -> String {
  let midnight = Instant.parse("2027-01-01T00:00");
  with fixed_clock(midnight);
  return build_report();
}

fn for_each<T, R: Effects>(items: Array<T>, action: (T) needs [R] -> Unit) needs [R] -> Unit;

fn timed<T, R: Effects>(label: String, action: () needs [R] -> T) needs [Clock, Log, R] -> T;

fn attempt<T, E, R: Effects>(action: () needs [Fail<E>, R] -> T) needs [R] -> Result<T, E> {
  with fail_to_result<E>();
  let value = action();
  return Ok(value);
}

fn load_invoices(ids: Array<InvoiceId>) needs [Task, Http, Fail<ApiError>] -> Array<Invoice> {
  let actions = Array.map(ids, id => () => load(id));
  return Task.all(actions);
}

fn profile(id: UserId) needs [Task, Http, Fail<ApiError>] -> Profile {
  let loaded = Task.join({
    user: () => load_user(id),
    orders: () => load_orders(id),
  });
  return Profile { user: loaded.user, orders: loaded.orders };
}

fn fetch_price_list() needs [Task, Http, Fail<Array<ApiError>>] -> PriceList {
  let actions = [() => fetch_from("https://eu.mirror"), () => fetch_from("https://us.mirror")];
  return Task.first(actions);
}

fn load_quickly(ids: Array<InvoiceId>) needs [Task, Http, Fail<ApiError>, Fail<TimedOut>] -> Array<Invoice> {
  let limit = Duration.seconds(10i);
  return Task.within(limit, () => load_invoices(ids));
}

fn start_migration(request: Request) needs [Migrations] -> Response {
  let id = request.migration_id;
  Migrations.start(id);
  return Response { status: 202i, body: "/migrations/{id}" };
}

fn invoices_from(url: String) needs [Http, Generator<Invoice>] -> Unit {
  let response = Http.get(url);
  let page = decode_invoice_page(response.body);
  Array.for_each(page.invoices, invoice => Generator.yield(invoice));
  match page.next {
    More { url } => invoices_from(url),
    Done => (),
  };
}

handler log_each() needs [Log] -> Generator<Invoice> {
  yield(invoice) { Log.write("{invoice.id}"); }
}

fn backfill(cutoff: Instant) needs [Task, Http, Db] -> Unit {
  with feed_from(() => invoices_from("/invoices"));
  copy_pulled(cutoff);
}

fn copy_pulled(cutoff: Instant) needs [Feed<Invoice>, Db] -> Unit {
  let step = Feed.next();
  match step {
    End => (),
    Item { value } => {
      let too_old = value.issued_at < cutoff;
      match too_old {
        true => (),
        false => {
          Db.save(value);
          copy_pulled(cutoff);
        },
      };
    },
  };
}

handler background_migrations() needs [Spawn<[Db, Log]>] -> Migrations {
  start(id) { Spawn.start(() => run_migration(id)); }
}

fn main() -> Unit {
  with native_tasks();
  with sqlite_db("app.db");
  with print_log();
  with spawn_scope<[Db, Log]>();
  with background_migrations();
  serve(routes);
}
"#,
    );
}

#[test]
fn parenthesizes_a_record_in_a_match_scrutinee() {
    expression("match (Loading { query }) { _ => 1i, }");
}

#[test]
fn reports_two_positional_constructor_arguments() {
    assert_eq!(expression_failure("Some(a, b)"), "expected `)`, found `,`");
}

#[test]
fn reports_type_arguments_without_a_qualified_call() {
    assert_eq!(
        expression_failure("Feel<Int>"),
        "expected `.`, found the end of the file"
    );
}

#[test]
fn reports_interpolation_in_an_import_path() {
    assert_eq!(
        parse_failure("from \"{path}\" import { x };"),
        "an import path is a plain string without interpolation"
    );
}

#[test]
fn reports_a_with_block_in_expression_position_without_braces() {
    assert_eq!(
        expression_failure("with a();"),
        "the line form of `with` holds one handler; write one `with` line for each"
    );
}
