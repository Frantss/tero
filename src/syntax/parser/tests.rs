use super::parse;
use crate::diagnostic::render_all;
use crate::syntax::ast::{
    Callee, Declaration, ExpressionKind, FunctionDeclaration, PatternKind, Program, Statement,
    TextPart,
};
use std::collections::HashSet;
use std::fs;

const ERROR_EXAMPLES_THAT_FAIL_TO_PARSE: [&str; 3] =
    ["nested_call", "guard_after_name", "single_step_pipe"];

fn parse_program(source: &str) -> Program {
    parse(source, "test.tero")
        .unwrap_or_else(|diagnostics| panic!("{}", render_all(&diagnostics, "test.tero", source)))
}

fn parse_error(source: &str) -> String {
    let diagnostics = parse(source, "test.tero").expect_err("source fails to parse");
    render_all(&diagnostics, "test.tero", source)
}

fn function_named(program: &Program, name: &str) -> FunctionDeclaration {
    program
        .declarations
        .iter()
        .find_map(|declaration| match declaration {
            Declaration::Function(function) if function.name.name == name => Some(function.clone()),
            _ => None,
        })
        .expect("function exists")
}

fn body_of(source: &str) -> FunctionDeclaration {
    function_named(&parse_program(source), "f")
}

fn example_paths(directory: &str) -> Vec<std::path::PathBuf> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/examples");
    let mut paths: Vec<_> = fs::read_dir(format!("{root}{directory}"))
        .expect("examples directory exists")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "tero")
        })
        .collect();
    paths.sort();
    paths
}

fn stem(path: &std::path::Path) -> String {
    path.file_stem()
        .expect("file stem")
        .to_string_lossy()
        .to_string()
}

#[test]
fn parses_every_example_that_is_valid_syntax() {
    let mut paths = example_paths("");
    paths.extend(
        example_paths("/errors")
            .into_iter()
            .filter(|path| !ERROR_EXAMPLES_THAT_FAIL_TO_PARSE.contains(&stem(path).as_str())),
    );
    assert!(!paths.is_empty());
    for path in paths {
        let source = fs::read_to_string(&path).expect("readable example");
        let file = path.display().to_string();
        if let Err(diagnostics) = parse(&source, &file) {
            panic!("{}", render_all(&diagnostics, &file, &source));
        }
    }
}

#[test]
fn rejects_the_syntax_error_examples_with_their_expected_message() {
    for name in ERROR_EXAMPLES_THAT_FAIL_TO_PARSE {
        let base = format!("{}/examples/errors/{name}", env!("CARGO_MANIFEST_DIR"));
        let source = fs::read_to_string(format!("{base}.tero")).expect("readable example");
        let expected = fs::read_to_string(format!("{base}.err")).expect("readable expectation");
        let rendered = parse_error(&source);
        assert!(
            rendered.contains(expected.trim()),
            "{name}: {rendered} does not contain {expected}"
        );
    }
}

#[test]
fn every_node_id_is_unique() {
    let path = example_paths("")
        .into_iter()
        .find(|path| stem(path) == "shapes")
        .expect("example");
    let program = parse_program(&fs::read_to_string(path).expect("readable example"));
    let debug = format!("{program:#?}");
    let numbers: Vec<u32> = debug
        .split("NodeId(")
        .skip(1)
        .map(|rest| {
            let digits: String = rest
                .trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse().expect("node id number")
        })
        .collect();
    let unique: HashSet<u32> = numbers.iter().copied().collect();
    assert!(numbers.len() > 20);
    assert_eq!(unique.len(), numbers.len());
}

#[test]
fn reports_line_and_column_of_a_nested_call() {
    let rendered = parse_error("fn f() -> Unit {\n  Console.print(g(1))\n}");
    assert!(rendered.starts_with("test.tero:2:17: error: a call's arguments must be leaves"));
}

#[test]
fn parses_imports_and_rejects_late_imports() {
    let program =
        parse_program("from \"host/terminal\" import { terminal }\nfn f() -> Unit { () }");
    assert_eq!(program.imports[0].library, "host/terminal");
    assert_eq!(program.imports[0].names[0].name, "terminal");
    let rendered = parse_error("fn f() -> Unit { () }\nfrom \"host/terminal\" import { terminal }");
    assert!(rendered.contains("imports come before all declarations"));
}

#[test]
fn needs_empty_list_is_rejected() {
    let rendered = parse_error("fn f() needs [] -> Unit { () }");
    assert!(rendered.contains("a function without effects leaves out `needs`"));
}

#[test]
fn parses_needs_with_generic_effect_and_nested_types() {
    let function = body_of(
        "fn f(value: Result<Int, Text>) needs [Console, Fail<Result<Int, E>>] -> Unit { () }",
    );
    assert_eq!(function.needs.len(), 2);
    assert_eq!(function.needs[1].name.name, "Fail");
    assert_eq!(function.needs[1].arguments[0].name.name, "Result");
    assert_eq!(function.needs[1].arguments[0].arguments.len(), 2);
    assert_eq!(function.parameters[0].parameter_type.arguments.len(), 2);
}

#[test]
fn block_result_is_the_last_expression() {
    let function = body_of("fn f() -> Int {\n  let a = 1\n  a\n}");
    assert_eq!(function.body.statements.len(), 1);
    assert!(matches!(function.body.result.kind, ExpressionKind::Name(ref name) if name == "a"));
    let one_line = body_of("fn f() -> Int { 1 }");
    assert!(one_line.body.statements.is_empty());
}

#[test]
fn block_must_end_with_an_expression() {
    assert!(
        parse_error("fn f() -> Int { let a = 1 }").contains("a block must end with an expression")
    );
    assert!(parse_error("fn f() -> Int { }").contains("a block must end with an expression"));
}

#[test]
fn statements_must_start_on_new_lines() {
    let rendered = parse_error("fn f() -> Int {\n  g() h()\n}");
    assert!(rendered.contains("test.tero:2:7"));
    assert!(rendered.contains("expected a new line"));
}

#[test]
fn a_call_parenthesis_on_the_next_line_does_not_continue_the_name() {
    let function = body_of("fn f() -> Int {\n  x\n  (1)\n}");
    assert_eq!(function.body.statements.len(), 1);
    assert!(matches!(
        function.body.result.kind,
        ExpressionKind::Integer(1)
    ));
}

#[test]
fn binary_operators_and_pipes_continue_on_the_next_line() {
    let sum = body_of("fn f() -> Int {\n  1\n  + 2\n}");
    assert!(sum.body.statements.is_empty());
    let pipe = body_of("fn f() -> Unit {\n  x\n  |> g()\n  |> h(1)\n}");
    assert!(
        matches!(pipe.body.result.kind, ExpressionKind::Pipe { ref steps, .. } if steps.len() == 2)
    );
}

#[test]
fn arithmetic_precedence_and_associativity() {
    let function = body_of("fn f() -> Bool { 1 + 2 * 3 - 4 == 3 }");
    let ExpressionKind::Binary { left, .. } = function.body.result.kind else {
        panic!("comparison expected");
    };
    let ExpressionKind::Binary {
        operator, right, ..
    } = left.kind
    else {
        panic!("subtraction expected");
    };
    assert_eq!(operator, crate::syntax::ast::BinaryOperator::Subtract);
    assert!(matches!(right.kind, ExpressionKind::Integer(4)));
}

#[test]
fn grouping_parentheses_change_precedence_and_are_not_leaves() {
    let grouped = body_of("fn f() -> Int { (1 + 2) * 3 }");
    assert!(matches!(
        grouped.body.result.kind,
        ExpressionKind::Binary { .. }
    ));
    assert!(parse_error("fn f() -> Int { g((1 + 2)) }").contains("must be leaves"));
}

#[test]
fn unit_literal_and_unit_pattern() {
    let function = body_of("fn f() -> Unit { match () { () -> () } }");
    let ExpressionKind::Match { scrutinee, arms } = function.body.result.kind else {
        panic!("match expected");
    };
    assert!(matches!(scrutinee.kind, ExpressionKind::Unit));
    assert!(matches!(arms[0].pattern.kind, PatternKind::Unit));
}

#[test]
fn call_arguments_must_be_leaves() {
    for source in [
        "fn f() -> Unit { g(h(1)) }",
        "fn f() -> Unit { g(1 + 2) }",
        "fn f() -> Unit { Console.print(match x { _ -> 1 }) }",
        "fn f() -> Unit { x |> g(h(1)) |> k() }",
        "fn f() -> Unit {\n  provide h(g(1))\n  ()\n}",
        "fn f() -> Unit { Point { x: g(1) } }",
        "fn f() -> Unit { Ok(g(1)) }",
        "fn f() -> Unit { x.y.z |> Ok(g(1)) |> k() }",
    ] {
        assert!(parse_error(source).contains("must be leaves"), "{source}");
    }
}

#[test]
fn leaves_include_literals_fields_constructors_and_ok() {
    parse_program(
        "fn f() -> Unit { g(1, \"t\", true, (), x, x.y.z, Point { x: 1, y }, Dot, Ok(Point { x: user.age }), \"{a.b}\") }",
    );
}

#[test]
fn pipe_rules() {
    assert!(
        parse_error("fn f() -> Int { 4 |> double() }").contains("a pipe needs at least two steps")
    );
    assert!(
        parse_error("fn f() -> Int { g(1) |> a() |> b() }")
            .contains("a pipe's head must be a leaf")
    );
    assert!(
        parse_error("fn f() -> Int { 1 |> a |> b() }")
            .contains("expected `(` right after the name")
    );
    assert!(parse_error("fn f() -> Int { 1 |> a() |> b() + 1 }").contains("expected a new line"));
}

#[test]
fn pipe_steps_cover_functions_operations_and_constructors() {
    let function = body_of("fn f() -> Unit { 5 |> double() |> add(3) |> Console.print() |> Ok() }");
    let ExpressionKind::Pipe { head, steps } = function.body.result.kind else {
        panic!("pipe expected");
    };
    assert!(matches!(head.kind, ExpressionKind::Integer(5)));
    assert_eq!(steps.len(), 4);
    assert!(matches!(&steps[0].callee, Callee::Function(name) if name.name == "double"));
    assert_eq!(steps[1].arguments.len(), 1);
    assert!(
        matches!(&steps[2].callee, Callee::Operation { effect, operation } if effect.name == "Console" && operation.name == "print")
    );
    assert!(matches!(&steps[3].callee, Callee::Constructor(name) if name.name == "Ok"));
}

#[test]
fn guard_rules() {
    let rendered = parse_error("fn f() -> Int { match x { _ when true -> 1 } }");
    assert!(rendered.contains("a guard cannot follow `_` or a bare name"));
    assert!(
        parse_error("fn f() -> Int { match x { n when n > 1 -> 1 } }")
            .contains("a guard cannot follow")
    );
    let function = body_of(
        "fn f() -> Int { match x { Circle { radius } when radius > 10 -> 1\n 0 when true -> 2\n _ -> 3 } }",
    );
    let ExpressionKind::Match { arms, .. } = function.body.result.kind else {
        panic!("match expected");
    };
    assert!(arms[0].guard.is_some());
    assert!(arms[1].guard.is_some());
    assert!(arms[2].guard.is_none());
}

#[test]
fn match_arms_each_start_a_line() {
    parse_program("fn f() -> Int { match x { 0 -> 1\n _ -> 2 } }");
    let rendered = parse_error("fn f() -> Int { match x { 0 -> 1 _ -> 2 } }");
    assert!(rendered.contains("expected a new line"));
}

#[test]
fn match_scrutinee_cannot_be_a_brace_construct() {
    assert!(
        parse_error("fn f() -> Int { match Point { x: 1 } { _ -> 1 } }").contains("test.tero:1:")
    );
    parse_program("fn f() -> Int { match (Point { x: 1 }) { _ -> 1 } }");
    let function = body_of("fn f() -> Int { match Dot { Dot -> 1 } }");
    let ExpressionKind::Match { scrutinee, .. } = function.body.result.kind else {
        panic!("match expected");
    };
    assert!(
        matches!(scrutinee.kind, ExpressionKind::Construct { ref fields, .. } if fields.is_empty())
    );
}

#[test]
fn constructs_allow_braces_inside_arms_and_blocks_of_a_scrutinee_match() {
    parse_program("fn f() -> Int { match x { _ -> Point { x: 1 } } }");
}

#[test]
fn construct_brace_must_be_on_the_same_line() {
    let function = body_of("fn f() -> Int {\n  Dot\n  { 1 }\n}");
    assert_eq!(function.body.statements.len(), 1);
}

#[test]
fn construct_puns_become_name_expressions() {
    let function = body_of("fn f() -> Int { Point { x: 1, y } }");
    let ExpressionKind::Construct {
        constructor,
        fields,
    } = function.body.result.kind
    else {
        panic!("construct expected");
    };
    assert_eq!(constructor.name, "Point");
    assert!(matches!(fields[0].value.kind, ExpressionKind::Integer(1)));
    assert!(matches!(fields[1].value.kind, ExpressionKind::Name(ref name) if name == "y"));
    assert_ne!(fields[1].value.id, function.body.result.id);
    assert!(
        parse_error("fn f() -> Int { Point { } }").contains("a record literal lists its fields")
    );
}

#[test]
fn variant_without_payload_is_an_empty_construct() {
    let function = body_of("fn f() -> Int { Dot }");
    assert!(matches!(
        function.body.result.kind,
        ExpressionKind::Construct { ref fields, .. } if fields.is_empty()
    ));
}

#[test]
fn ok_and_err_are_constructor_calls() {
    let function = body_of("fn f() -> Int { Ok(x) }");
    assert!(matches!(
        function.body.result.kind,
        ExpressionKind::Call { callee: Callee::Constructor(ref name), ref arguments } if name.name == "Ok" && arguments.len() == 1
    ));
}

#[test]
fn text_interpolation_becomes_field_chains() {
    let function = body_of("fn f() -> Text { \"a {user.address.city} b {n}\" }");
    let ExpressionKind::Text(parts) = function.body.result.kind else {
        panic!("text expected");
    };
    assert_eq!(parts.len(), 4);
    assert!(matches!(&parts[0], TextPart::Literal(text) if text == "a "));
    let TextPart::Interpolation(chain) = &parts[1] else {
        panic!("interpolation expected");
    };
    let ExpressionKind::Field { record, field } = &chain.kind else {
        panic!("field expected");
    };
    assert_eq!(field.name, "city");
    assert!(matches!(&record.kind, ExpressionKind::Field { field, .. } if field.name == "address"));
    assert!(
        matches!(&parts[3], TextPart::Interpolation(name) if matches!(&name.kind, ExpressionKind::Name(text) if text == "n"))
    );
    let empty = body_of("fn f() -> Text { \"\" }");
    assert!(matches!(empty.body.result.kind, ExpressionKind::Text(ref parts) if parts.is_empty()));
}

#[test]
fn patterns_cover_every_form() {
    let function = body_of(
        "fn f() -> Int { match x {\n 0 -> 1\n \"t\" -> 1\n true -> 1\n false -> 1\n () -> 1\n Dot -> 1\n Ok(Err(n)) -> 1\n P { x: 0, y, .. } -> 1\n Q { .. } -> 1\n R { a, } -> 1\n n -> 1\n} }",
    );
    let ExpressionKind::Match { arms, .. } = function.body.result.kind else {
        panic!("match expected");
    };
    let kinds: Vec<&PatternKind> = arms.iter().map(|arm| &arm.pattern.kind).collect();
    assert!(matches!(kinds[0], PatternKind::Integer(0)));
    assert!(matches!(kinds[1], PatternKind::Text(text) if text == "t"));
    assert!(matches!(kinds[2], PatternKind::Boolean(true)));
    assert!(matches!(kinds[3], PatternKind::Boolean(false)));
    assert!(matches!(kinds[4], PatternKind::Unit));
    assert!(
        matches!(kinds[5], PatternKind::Constructor { fields, rest: false, .. } if fields.is_empty())
    );
    assert!(
        matches!(kinds[6], PatternKind::Positional { argument, .. } if matches!(argument.kind, PatternKind::Positional { .. }))
    );
    let PatternKind::Constructor { fields, rest, .. } = kinds[7] else {
        panic!("record pattern expected");
    };
    assert!(*rest);
    assert!(matches!(fields[0].pattern.kind, PatternKind::Integer(0)));
    assert!(matches!(&fields[1].pattern.kind, PatternKind::Binding(name) if name == "y"));
    assert!(
        matches!(kinds[8], PatternKind::Constructor { fields, rest: true, .. } if fields.is_empty())
    );
    assert!(
        matches!(kinds[9], PatternKind::Constructor { fields, rest: false, .. } if fields.len() == 1)
    );
    assert!(matches!(kinds[10], PatternKind::Binding(name) if name == "n"));
}

#[test]
fn rest_pattern_must_come_last_and_text_patterns_are_plain() {
    assert!(
        parse_error("fn f() -> Int { match x { P { .., y } -> 1 } }")
            .contains("(`..` must come last)")
    );
    assert!(
        parse_error("fn f() -> Int { match x { \"a{b}\" -> 1 } }")
            .contains("a text pattern cannot contain interpolation")
    );
}

#[test]
fn provide_statements_with_type_arguments_and_leaf_arguments() {
    let function = body_of(
        "fn f() -> Int {\n  provide fail_to_result<Range>()\n  provide prefixed(\"[a] \", x)\n  1\n}",
    );
    let Statement::Provide(first) = &function.body.statements[0] else {
        panic!("provide expected");
    };
    assert_eq!(first.handler.name, "fail_to_result");
    assert_eq!(first.type_arguments[0].name.name, "Range");
    assert!(first.arguments.is_empty());
    let Statement::Provide(second) = &function.body.statements[1] else {
        panic!("provide expected");
    };
    assert_eq!(second.arguments.len(), 2);
    assert!(parse_error("fn f() -> Int {\n  provide h\n  1\n}").contains("expected `(`"));
}

#[test]
fn nested_blocks_and_let_with_block_value() {
    let function = body_of(
        "fn f() -> Int {\n  let area = {\n    let w = 4\n    w * 5\n  }\n  {\n    show(area)\n  }\n  area\n}",
    );
    assert_eq!(function.body.statements.len(), 2);
    let Statement::Let(binding) = &function.body.statements[0] else {
        panic!("let expected");
    };
    assert!(matches!(binding.value.kind, ExpressionKind::Block(_)));
    assert!(matches!(
        function.body.statements[1],
        Statement::Expression(ref expression) if matches!(expression.kind, ExpressionKind::Block(_))
    ));
}

#[test]
fn abort_takes_one_leaf() {
    let function = body_of("fn f() -> Int { abort(x) }");
    assert!(matches!(
        function.body.result.kind,
        ExpressionKind::Abort(_)
    ));
    assert!(parse_error("fn f() -> Int { abort(g(1)) }").contains("must be leaves"));
    assert!(parse_error("fn f() -> Int { abort(1, 2) }").contains("abort takes exactly one value"));
}

#[test]
fn parses_type_declarations() {
    let program = parse_program(
        "type P = { x: Int, y: Int, }\ntype S =\n  | A { f: Int }\n  | B\n  | C { g: Text, h: Result<Int, Text> }\n",
    );
    assert_eq!(program.declarations.len(), 2);
    assert!(parse_error("type P = { }").contains("a record needs at least one field"));
    assert!(parse_error("type P = Q").contains("to start a record or"));
}

#[test]
fn parses_effects_and_handlers() {
    let program = parse_program(
        "effect Search {\n  found(value: Int) -> Unit\n  missed() -> Unit\n}\n\nhandler printing(prefix: Text) needs [Console] -> Search {\n  found(value) { Console.print(\"{prefix}{value}\") }\n  missed() { () }\n}\n\nhandler stop() -> Fail<Text> {\n  fail(error) { abort(error) }\n}\n",
    );
    let Declaration::Effect(effect) = &program.declarations[0] else {
        panic!("effect expected");
    };
    assert_eq!(effect.operations.len(), 2);
    assert_eq!(effect.operations[0].parameters[0].name.name, "value");
    let Declaration::Handler(handler) = &program.declarations[1] else {
        panic!("handler expected");
    };
    assert_eq!(handler.needs.len(), 1);
    assert_eq!(handler.effect.name.name, "Search");
    assert_eq!(handler.operations[0].parameters[0].name.name, "value");
    let Declaration::Handler(failing) = &program.declarations[2] else {
        panic!("handler expected");
    };
    assert_eq!(failing.effect.arguments[0].name.name, "Text");
    assert!(
        parse_error("handler h() needs [] -> Console { }")
            .contains("a handler without effects leaves out")
    );
}

#[test]
fn effect_and_handler_items_each_start_a_line() {
    assert!(parse_error("effect E { a() -> Unit b() -> Unit }").contains("expected a new line"));
    assert!(
        parse_error("handler h() -> E { a() { () } b() { () } }").contains("expected a new line")
    );
}

#[test]
fn lexer_errors_surface_as_parse_errors() {
    assert!(parse_error("fn f() -> Text { \"open }").contains("test.tero:1:18"));
}

#[test]
fn reports_unexpected_tokens_with_what_was_found() {
    assert!(parse_error("fn f() -> Int { 1 + }").contains("expected an expression, found `}`"));
    assert!(parse_error("fn f( -> Int { 1 }").contains("expected a parameter name"));
    assert!(
        parse_error("fn f() Int { 1 }")
            .contains("expected `->` and a return type, found the name `Int`")
    );
    assert!(parse_error("let x = 1").contains("expected `type`, `effect`, `handler` or `fn`"));
}
