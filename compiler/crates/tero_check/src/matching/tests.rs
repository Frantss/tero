use tero_ast::{NodeIdGen, Program};
use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Stop, compile, sources_for};
use tero_rules::matching::{arm, coverage, guard};
use tero_rules::{RuleId, bindings};
use tero_types::{Binding, Constructor, TemplatePiece, Test};

use super::matrix::{Column, Predicate};
use super::*;

fn project(source: &str) -> VirtualProject {
    VirtualProject::new()
        .with_file(
            "project.tero",
            include_str!("../../../../programs/hello/project.tero"),
        )
        .with_file(
            "app/mod.tero",
            include_str!("../../../../programs/hello/app/mod.tero"),
        )
        .with_file(
            "app/main.tero",
            "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n",
        )
        .with_file("app/test_case.tero", source)
}

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    compile(&project(source), BuildMode::Program, Stop::AfterCheck).diagnostics
}

fn accepts(source: &str) {
    let found = diagnostics(source);
    assert!(found.is_empty(), "{source}\n{found:#?}");
}

fn rejects(source: &str, rule: RuleId) -> Diagnostic {
    let found = diagnostics(source);
    let expected = if rule.binds() {
        Code::Rule(rule)
    } else {
        Code::Undecided(rule)
    };
    assert_eq!(
        found.iter().map(|d| d.code).collect::<Vec<_>>(),
        [expected],
        "{source}\n{found:#?}"
    );
    found.into_iter().next().unwrap()
}

fn inspect(source: &str, test: impl FnOnce(Context, Vec<&DecisionPlan>)) {
    let mode = BuildMode::Program;
    let sources = sources_for(&project(source), mode);
    let mut diagnostics = Diagnostics::new();
    let mut ids = NodeIdGen::default();
    let mut files = Vec::new();
    for file in sources.files() {
        let tokens = tero_lexer::lex(file, &mut diagnostics);
        files.push(tero_parser::parse(
            file,
            &tokens,
            &mut ids,
            &mut diagnostics,
        ));
    }
    let program = Program { files };
    let graph = tero_project::build_graph(&sources, &program, &mut diagnostics);
    let resolved = tero_resolve::resolve(&sources, &program, &graph, &mut diagnostics);
    let input = CheckInput {
        sources: &sources,
        program: &program,
        graph: &graph,
        resolved: &resolved,
        mode,
        roots: tero_base::Roots::Entry,
    };
    let typed = crate::check(&input, &mut diagnostics);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    let user = sources.find("app/test_case.tero").unwrap().id;
    struct Sites(Vec<NodeId>);
    impl Visit for Sites {
        fn expr(&mut self, expr: &Expr) {
            if matches!(expr.kind, ExprKind::Match(_)) {
                self.0.push(expr.id)
            }
        }
        fn stmt(&mut self, stmt: &Stmt) {
            if let Stmt::Let(binding) = stmt
                && !matches!(
                    binding.pattern.kind,
                    PatternKind::Bind(_) | PatternKind::Wildcard
                )
            {
                self.0.push(binding.pattern.id);
            }
        }
    }
    let mut sites = Sites(Vec::new());
    tero_ast::visit::walk_file(
        &mut sites,
        program.files.iter().find(|file| file.file == user).unwrap(),
    );
    let plans = sites.0.iter().map(|id| &typed.matches[id]).collect();
    test(
        Context {
            input: &input,
            typed: &typed,
            b: typed.builtins.unwrap(),
        },
        plans,
    );
}

fn case(ty: &str, arms: &str) -> String {
    format!("fn pick(x: {ty}) -> Int {{\n  return match x {{ {arms} }};\n}}\n")
}

#[test]
fn branching_and_arm_values_are_fixed_by_the_grammar() {
    accepts(&case("Bool", "true => { return 1i; }, false => 0i"));
    rejects(
        "fn pick(x: Bool) -> Int { return if x { 1i } else { 2i }; }",
        tero_rules::lexical::end::SEMICOLON,
    );
    rejects(
        &case("Bool", "true => , false => 0i"),
        tero_rules::notation::GRAMMAR,
    );
    rejects(
        &case("Int", "(1i) => 1i, _ => 0i"),
        tero_rules::notation::GRAMMAR,
    );
    rejects(&case("Int", "1i..3i => 0i, _ => 1i"), matching::guard::FORM);
    rejects(&case("Bool", "Bool {} => 1i"), matching::pattern::KINDS);
    rejects(&case("Bool", "true => 1i, false => false"), arm::TYPE);
    rejects(
        &case("Int", "1.0f.. => 0i, _ => 1i"),
        matching::range::TYPES,
    );
}

#[test]
fn only_int_and_decimal_have_range_patterns() {
    rejects(
        &case("Float", "0.0f..=0.5f => 0i, _ => 1i"),
        matching::range::TYPES,
    );
    rejects(
        &case("String", "\"a\"..=\"m\" => 0i, _ => 1i"),
        matching::range::TYPES,
    );
    rejects(
        &case("Int", "1i..=2.0d => 0i, _ => 1i"),
        matching::range::TYPES,
    );
}

const LEAST_STEP: &str = "0.0000000000000000000000000001d";

#[test]
fn a_decimal_literal_matches_by_value_so_a_second_scale_of_it_is_unreachable() {
    accepts(&case("Decimal", "-1.5d => 0i, 2.50d => 1i, _ => 2i"));
    rejects(
        &case("Decimal", "1.0d => 0i, 1.00d => 1i, _ => 2i"),
        arm::UNREACHABLE,
    );
    rejects(
        &case("Decimal", "0.0d => 0i, -0.00d => 1i, _ => 2i"),
        arm::UNREACHABLE,
    );
    rejects(
        &case("Decimal", "1.0d | 2.0d => 0i, 2.00d => 1i, _ => 2i"),
        arm::UNREACHABLE,
    );
    rejects(&case("Decimal", "1.0d => 0i"), coverage::COMPLETE);
}

#[test]
fn a_decimal_pattern_needs_a_decimal_matched_value() {
    for ty in ["Float", "Int", "String"] {
        let found = diagnostics(&case(ty, "1.0d => 0i, _ => 1i"));
        assert!(!found.is_empty(), "{ty}");
        let found = diagnostics(&case(ty, "1.0d..=2.0d => 0i, _ => 1i"));
        assert!(!found.is_empty(), "{ty} range");
    }
    for pattern in [
        "1i => 0i, _ => 1i",
        "1i..=2i => 0i, _ => 1i",
        "\"1\" => 0i, _ => 1i",
    ] {
        assert!(
            !diagnostics(&case("Decimal", pattern)).is_empty(),
            "{pattern}"
        );
    }
}

#[test]
fn a_decimal_range_is_empty_by_value_not_by_scale() {
    rejects(
        &case("Decimal", "2.0d..=1.50d => 0i, _ => 1i"),
        matching::range::EMPTY,
    );
    rejects(
        &case("Decimal", "-1.0d..=-1.5d => 0i, _ => 1i"),
        matching::range::EMPTY,
    );
    accepts(&case("Decimal", "1.0d..=1.00d => 0i, _ => 1i"));
    accepts(&case("Decimal", "-0.0d..=0.00d => 0i, _ => 1i"));
}

#[test]
fn decimal_ranges_cover_only_when_no_decimal_lies_between_them() {
    accepts(&case(
        "Decimal",
        "..=0.9999999999999999999999999999d => 0i, 1.0d.. => 1i",
    ));
    let gap = rejects(
        &case("Decimal", "..=0.9d => 0i, 1.0d.. => 1i"),
        coverage::COMPLETE,
    );
    assert!(gap.message.contains("`0.91d`"), "{}", gap.message);
    accepts(&case(
        "Decimal",
        "..=1.0d => 0i, 1.000000000000000000000000001d.. => 1i",
    ));
    let gap = rejects(
        &case(
            "Decimal",
            "..=1.0d => 0i, 1.000000000000000000000000002d.. => 1i",
        ),
        coverage::COMPLETE,
    );
    assert!(
        gap.message.contains("`1.000000000000000000000000001d`"),
        "{}",
        gap.message
    );
    accepts(&case(
        "Decimal",
        &format!("..=-{LEAST_STEP} => 0i, 0.0d => 1i, {LEAST_STEP}.. => 2i"),
    ));
    let gap = rejects(
        &case(
            "Decimal",
            "..=0.0d => 0i, 0.0000000000000000000000000002d.. => 1i",
        ),
        coverage::COMPLETE,
    );
    assert!(
        gap.message.contains(&format!("`{LEAST_STEP}`")),
        "{}",
        gap.message
    );
}

#[test]
fn the_gap_between_decimals_grows_with_their_magnitude() {
    accepts(&case(
        "Decimal",
        "..=9_999_999_999_999_999_999_999_999.998d => 0i, 9_999_999_999_999_999_999_999_999.999d.. => 1i",
    ));
    let gap = rejects(
        &case(
            "Decimal",
            "..=9_999_999_999_999_999_999_999_999.997d => 0i, 9_999_999_999_999_999_999_999_999.999d.. => 1i",
        ),
        coverage::COMPLETE,
    );
    assert!(
        gap.message
            .contains("`9_999_999_999_999_999_999_999_999.998d`"),
        "{}",
        gap.message
    );
    accepts(&case(
        "Decimal",
        "..=-9_999_999_999_999_999_999_999_999.999d => 0i, -9_999_999_999_999_999_999_999_999.998d.. => 1i",
    ));
    accepts(&case(
        "Decimal",
        "..=-5.0d => 0i, -4.999999999999999999999999999d..=-0.5d => 1i, -0.4999999999999999999999999999d.. => 2i",
    ));
    rejects(
        &case(
            "Decimal",
            "..=-5.0d => 0i, -4.99999999999999999999999999d..=-0.5d => 1i, -0.4999999999999999999999999999d.. => 2i",
        ),
        coverage::COMPLETE,
    );
}

#[test]
fn decimal_ranges_overlap_in_order_and_a_later_arm_inside_an_earlier_one_is_unreachable() {
    accepts(&case(
        "Decimal",
        "0.0d..=10.0d => 0i, 5.0d..=20.0d => 1i, _ => 2i",
    ));
    rejects(
        &case("Decimal", "0.0d..=10.0d => 0i, 5.0d..=6.0d => 1i, _ => 2i"),
        arm::UNREACHABLE,
    );
    rejects(
        &case("Decimal", "0.0d..=10.0d => 0i, 10.00d => 1i, _ => 2i"),
        arm::UNREACHABLE,
    );
    rejects(
        &case(
            "Decimal",
            "..=0.0d => 0i, 0.0d.. => 1i, _ => 2i, 0.0d => 3i",
        ),
        arm::UNREACHABLE,
    );
    rejects(
        &case("Decimal", "0.0d.. => 0i, ..=0.0d => 1i, 0.0d => 2i"),
        arm::UNREACHABLE,
    );
    accepts(&case(
        "Decimal",
        "0.0d..=10.0d when true => 0i, ..=5.0d => 1i, 5.000000000000000000000000001d.. => 2i",
    ));
}

#[test]
fn a_guarded_decimal_range_covers_nothing() {
    rejects(
        &case(
            "Decimal",
            "..=0.0d when true => 0i, 0.0000000000000000000000000001d.. => 1i",
        ),
        matching::guard::NO_COVERAGE,
    );
}

#[test]
fn decimal_patterns_work_inside_other_patterns() {
    accepts(
        "type Money = brand Decimal;
type Line = { price: Money, count: Int };
fn pick(a: Decimal, b: Int, line: Line) -> Int {
  let sized = match a, b {
    ..=0.0d, _ => 0i,
    0.01d..=9.99d, 0i => 1i,
    0.01d..=9.99d, _ => 2i,
    10.0d.., ..=0i => 3i,
    10.0d.., 1i.. => 4i,
    _, _ => 5i,
  };
  let priced = match line {
    Line { price: Money { value: 0.0d }, ... } => 0i,
    Line { price: Money { value: ..=0.0d }, count } => count,
    Line { price: Money { value }, ... } when value > 1.0d => 1i,
    Line { ... } => 2i,
  };
  return sized + priced;
}
",
    );
}

#[test]
fn signed_intervals_split_at_both_machine_bounds() {
    accepts(&case(
        "Int",
        "-9_223_372_036_854_775_808i => 1i, -9_223_372_036_854_775_807i..=9_223_372_036_854_775_806i => 2i, 9_223_372_036_854_775_807i => 3i",
    ));
    accepts(&case("Int", "..=-1i => 1i, 0i.. => 2i"));
    let hole = rejects(&case("Int", "..=-2i => 1i, 0i.. => 2i"), coverage::COMPLETE);
    assert!(hole.message.contains("`-1i`"));
    rejects(
        &case("Int", "..=2i => 1i, 3i.. => 2i, 0i..=4i => 3i"),
        arm::UNREACHABLE,
    );
    rejects(
        &case("Int", "3i..=2i => 1i, _ => 0i"),
        matching::range::EMPTY,
    );
    rejects(
        &case("Float", "1.0f => 0i, _ => 1i"),
        matching::literal::FLOAT,
    );
}

#[test]
fn time_and_unit_are_values() {
    accepts(&case("Unit", "() => 0i"));
    rejects(&case("Unit", "() => 0i, _ => 1i"), arm::UNREACHABLE);
    for (ty, value) in [
        ("Date", "@2020-01-01"),
        ("Time", "@12:34"),
        ("DateTime", "@2020-01-01T12:34"),
        ("Instant", "@2020-01-01T12:34Z"),
    ] {
        accepts(&case(ty, &format!("{value} => 0i, _ => 1i")));
        rejects(&case(ty, &format!("{value} => 0i")), coverage::COMPLETE);
        rejects(
            &case(ty, &format!("{value} => 0i, {value} => 1i, _ => 2i")),
            arm::UNREACHABLE,
        );
    }
    rejects(
        &case("Time", "@12:34 => 0i, @12:34:00 => 1i, _ => 2i"),
        arm::UNREACHABLE,
    );
}

#[test]
fn nested_sums_require_explicit_cases_at_each_path() {
    let decl = "type Side = | A | B;\ntype Pair = { left: Side, right: Side };\n";
    let pair = |arms| format!("{decl}{}", case("Pair", arms));
    accepts(&pair(
        "Pair { right: Side.B, left: Side.A } => 1i, Pair { ... } => 2i",
    ));
    accepts(&pair(
        "Pair { left, ... } => match left { Side.A => 0i, Side.B => 1i }",
    ));
    rejects(
        &pair("Pair { left: Side.A } => 0i"),
        matching::record::ALL_FIELDS,
    );
    rejects(
        &pair("Pair { left: _, ... } => 0i"),
        coverage::NO_WILDCARD_VARIANTS,
    );
    rejects(
        &pair(
            "Pair { left: Side.A, ... } => 0i, Pair { left, ... } => match left { Side.A => 1i, Side.B => 2i }",
        ),
        coverage::SOLE_NAME,
    );
    let side = |arms| format!("{decl}{}", case("Side", arms));
    accepts(&side("Side.A | Side.B => 1i"));
    rejects(
        &side("Side.A {} => 1i, Side.B => 0i"),
        matching::variant::NO_FIELDS,
    );
    rejects(&side("Side => 1i"), matching::r#type::PATTERN);
    rejects(
        &side("Side.A => 1i, _ => 0i"),
        coverage::NO_WILDCARD_VARIANTS,
    );
    rejects(
        &side("Side.A => 1i, other => match other { Side.A => 1i, Side.B => 2i }"),
        coverage::SOLE_NAME,
    );
    let hole = rejects(&side("Side.A => 1i"), coverage::COMPLETE);
    assert!(hole.message.contains("Side.B"));
    rejects(
        &case("Option<Int>", "Option.Some => 1i, Option.None => 0i"),
        matching::variant::BRACES,
    );
    rejects(
        &case(
            "Option<Int>",
            "Option.Some { value } | Option.None => value",
        ),
        matching::or::SAME_NAMES,
    );
    rejects(
        &case(
            "Option<Bool>",
            "Option.Some { value: true } => 1i, Option.None => 0i",
        ),
        coverage::COMPLETE,
    );
}

#[test]
fn brand_and_record_let() {
    let brand = |arms| format!("type Id = brand Int;\n{}", case("Id", arms));
    accepts(&brand("_ => 1i"));
    accepts(&brand("Id { value } => value"));
    accepts(&brand("Id { value: 0i } => 0i, Id { value: n } => n"));
    accepts(&brand("Id { ... } => 1i"));
    accepts("fn check_flag(x: Bool) -> Bool { let true | false as b = x; return b; }");
    let miss = rejects(
        "fn check_flag(x: Bool) -> Bool { let true | true as b = x; return b; }",
        bindings::r#let::PATTERN,
    );
    assert!(miss.message.contains("false"));
    rejects(
        "fn check_flag(x: Bool) -> Bool { let true = x; return x; }",
        bindings::r#let::PATTERN,
    );
    accepts("fn discard(x: Option<Int>) -> Int { let _ = x; return 1i; }");
    inspect(
        "type Pair = { a: Int, b: Int };\nfn pick(x: Pair) -> Int { let Pair { b, a } = x; return b - a; }",
        |_, plans| {
            let Decision::Arm { bindings, .. } = &plans[0].tree else {
                panic!()
            };
            assert_eq!(bindings[0].place.path, [Projection::Field(1)]);
            assert_eq!(bindings[1].place.path, [Projection::Field(0)]);
        },
    );
}

fn two_values(arms: &str) -> String {
    format!("fn pick(x: Int, y: Int) -> Int {{\n  return match x, y {{ {arms} }};\n}}\n")
}

const LINE: &str = "type Line = { label: String, count: Int, price: Decimal };\ntype Move = | Shift { start: Int, stop: Int } | Stay;\n";

fn with_line(body: &str) -> String {
    format!("{LINE}{body}")
}

#[test]
fn the_fields_of_a_record_or_variant_pattern_may_come_in_any_order() {
    accepts(&with_line(
        "fn pick(line: Line, move: Move) -> Int {
  let size = match line {
    Line { price, count, label } => count + Array.length([label]) + Array.length([price]),
  };
  let step = match move {
    Move.Shift { stop, start } => stop - start,
    Move.Stay => 0i,
  };
  return size + step;
}
",
    ));
}

#[test]
fn a_reordered_pattern_changes_no_omission_or_duplicate_rule() {
    let omitted = diagnostics(&with_line(
        "fn pick(line: Line) -> Int {\n  return match line { Line { price: _, label: _ } => 1i };\n}\n",
    ));
    assert_eq!(
        omitted.iter().map(|d| d.code).collect::<Vec<_>>(),
        [Code::Rule(matching::record::ALL_FIELDS)],
        "{omitted:#?}"
    );
    accepts(&with_line(
        "fn pick(line: Line) -> Int {\n  return match line { Line { price: _, label: _, ... } => 1i };\n}\n",
    ));
    let twice = diagnostics(&with_line(
        "fn pick(line: Line) -> Int {\n  return match line { Line { count, label: _, count, price: _ } => count };\n}\n",
    ));
    assert_eq!(
        twice.iter().map(|d| d.code).collect::<Vec<_>>(),
        [Code::Rule(tero_rules::names::shadow::NONE)],
        "{twice:#?}"
    );
}

#[test]
fn a_reordered_pattern_covers_and_overlaps_like_one_in_declaration_order() {
    let arms = |first: &str, second: &str| {
        with_line(&format!(
            "fn pick(line: Line) -> Int {{\n  return match line {{ {first} => 1i, {second} => 2i }};\n}}\n"
        ))
    };
    accepts(&arms(
        "Line { count: ..=0i, label: _, price: _ }",
        "Line { price: _, count: 1i.., label: _ }",
    ));
    rejects(
        &arms(
            "Line { label: _, count: _, price: _ }",
            "Line { price: _, label: _, count: _ }",
        ),
        arm::UNREACHABLE,
    );
    let hole = rejects(
        &arms(
            "Line { count: ..=0i, price: _, label: _ }",
            "Line { price: _, count: 2i.., label: _ }",
        ),
        coverage::COMPLETE,
    );
    assert!(hole.message.contains("count: 1i"), "{}", hole.message);
}

#[test]
fn an_or_pattern_stays_inside_one_column_and_no_form_joins_rows() {
    accepts(&two_values("0i | 1i, 0i..=8i => 1i, _, _ => 0i"));
    accepts(&two_values(
        "0i, 1i | 2i => 1i, 1i.., _ => 2i, ..=-1i, _ => 3i, 0i, _ => 4i",
    ));
    rejects(
        &two_values("0i, 0i | 1i, 1i => 1i, _, _ => 0i"),
        matching::several::COUNT,
    );
    rejects(
        &two_values("0i | 1i, 0i | 1i, 2i => 1i, _, _ => 0i"),
        matching::several::COUNT,
    );
    rejects(
        &two_values("0i, 0i | 1i, 1i, _ => 1i, _, _ => 0i"),
        matching::several::COUNT,
    );
    let hole = rejects(
        &two_values("0i | 1i, _ => 1i, 2i.., _ => 2i"),
        coverage::COMPLETE,
    );
    assert!(
        hole.message.contains("-9_223_372_036_854_775_808i, 0i"),
        "{}",
        hole.message
    );
    rejects(
        &two_values("0i | 1i, _ => 1i, 1i, 5i => 2i, _, _ => 0i"),
        arm::UNREACHABLE,
    );
}

#[test]
fn arrays_split_on_length_before_elements() {
    accepts(&case(
        "Array<Bool>",
        "[] => 0i, [true, ...r] => Array.length(r), [false, ...r] => Array.length(r)",
    ));
    let hole = rejects(
        &case("Array<Bool>", "[] => 0i, [true, ...r] => Array.length(r)"),
        coverage::COMPLETE,
    );
    assert!(hole.message.contains("[false]"));
    rejects(
        &case(
            "Array<Int>",
            "[_, ...r] => Array.length(r), [1i] => 1i, [] => 0i",
        ),
        arm::UNREACHABLE,
    );
    rejects(
        &case(
            "Array<Option<Int>>",
            "[_, ...r] => Array.length(r), [] => 0i",
        ),
        coverage::NO_WILDCARD_VARIANTS,
    );
    accepts(&case("Array<Never>", "[] => 0i"));
    accepts(&case("Option<Never>", "Option.None => 0i"));
    accepts(&case("Result<Int, Never>", "Result.Ok { value } => value"));
    rejects(
        &case(
            "Result<Int, Never>",
            "Result.Ok { value } => value, Result.Err { error } => error",
        ),
        arm::UNREACHABLE,
    );
}

fn bindings_of(tree: &Decision, found: &mut Vec<Binding>) {
    match tree {
        Decision::Arm {
            bindings,
            otherwise,
            ..
        } => {
            found.extend(bindings.iter().cloned());
            if let Some(next) = otherwise {
                bindings_of(next, found);
            }
        }
        Decision::Test {
            then, otherwise, ..
        } => {
            bindings_of(then, found);
            bindings_of(otherwise, found);
        }
        Decision::Switch { cases, default, .. } => {
            for (_, child) in cases {
                bindings_of(child, found);
            }
            if let Some(child) = default {
                bindings_of(child, found);
            }
        }
        Decision::Unreachable => {}
    }
}

#[test]
fn an_array_rest_stands_anywhere_and_binds_only_the_items_between() {
    let source = case(
        "Array<Int>",
        "[] => 0i, [first, ...middle, last] => first + last + Array.length(middle), [only] => only",
    );
    inspect(&source, |_, plans| {
        let mut found = Vec::new();
        bindings_of(&plans[0].tree, &mut found);
        let places: Vec<_> = found
            .iter()
            .flat_map(|binding| binding.place.path.last().cloned())
            .collect();
        for expected in [
            Projection::ArrayItem(0),
            Projection::ArrayItemFromEnd(0),
            Projection::ArrayRest {
                skip_front: 1,
                skip_back: 1,
            },
        ] {
            assert!(places.contains(&expected), "{expected:?} in {places:?}");
        }
    });
    inspect(
        &case(
            "Array<Int>",
            "[] => 0i, [...init, last] => last + Array.length(init)",
        ),
        |_, plans| {
            let mut found = Vec::new();
            bindings_of(&plans[0].tree, &mut found);
            let places: Vec<_> = found
                .iter()
                .flat_map(|binding| binding.place.path.last().cloned())
                .collect();
            assert!(
                places.contains(&Projection::ArrayItemFromEnd(0)),
                "{places:?}"
            );
            assert!(
                places.contains(&Projection::ArrayRest {
                    skip_front: 0,
                    skip_back: 1,
                }),
                "{places:?}"
            );
        },
    );
}

#[test]
fn lengths_zero_one_and_two_or_more_cover_every_array() {
    accepts(&case(
        "Array<Int>",
        "[] => 0i, [_] => 1i, [_, ..., _] => 2i",
    ));
    accepts(&case(
        "Array<Int>",
        "[] => 0i, [...init, last] => last + Array.length(init)",
    ));
    accepts(&case("Array<Int>", "[...] => 0i"));
    accepts(&case("Array<Int>", "[] => 0i, [_, ...] => 1i"));
    accepts(&case("Array<Int>", "[] => 0i, [..., _] => 1i"));
    let hole = rejects(
        &case("Array<Int>", "[] => 0i, [_, ..., _] => 2i"),
        coverage::COMPLETE,
    );
    assert!(hole.message.contains("[0i]"), "{}", hole.message);
    let hole = rejects(
        &case("Array<Int>", "[_] => 1i, [_, ..., _] => 2i"),
        coverage::COMPLETE,
    );
    assert!(hole.message.contains("[]"), "{}", hole.message);
}

#[test]
fn an_array_with_two_rests_is_one_rest_position_error() {
    rejects(
        &case("Array<Int>", "[_, ..., ..., _] => 0i, _ => 1i"),
        matching::array::REST_POSITION,
    );
    rejects(
        &case("Array<Int>", "[...init, ...tail] => 0i, _ => 1i"),
        matching::array::REST_POSITION,
    );
}

#[test]
fn a_prefix_and_a_suffix_cover_the_same_array_from_both_ends() {
    accepts(&case(
        "Array<Bool>",
        "[] => 0i, [_] => 1i, [true, ..., true] => 2i, [true, ..., false] => 3i, [false, ..., _] => 4i",
    ));
    let hole = rejects(
        &case(
            "Array<Bool>",
            "[] => 0i, [_] => 1i, [true, ..., true] => 2i, [false, ..., _] => 4i",
        ),
        coverage::COMPLETE,
    );
    assert!(hole.message.contains("[true, false]"), "{}", hole.message);
    accepts(&case(
        "Array<Bool>",
        "[true] => 1i, [false, ...] => 2i, [..., false] => 3i, [..., true] => 4i, [] => 0i",
    ));
    let hole = rejects(
        &case(
            "Array<Bool>",
            "[true] => 1i, [false, ...] => 2i, [..., true] => 4i, [] => 0i",
        ),
        coverage::COMPLETE,
    );
    assert!(hole.message.contains("[true, false]"), "{}", hole.message);
    accepts(&case(
        "Array<Bool>",
        "[] => 0i, [true, true, ..., true, true] => 1i, [_, _, ..., _, _] => 2i, [_] => 3i, [_, _] => 4i, [_, _, _] => 5i",
    ));
}

#[test]
fn a_suffix_that_an_earlier_arm_covers_is_unreachable() {
    rejects(
        &case("Array<Int>", "[] => 0i, [_, ...] => 1i, [..., _] => 2i"),
        arm::UNREACHABLE,
    );
    rejects(
        &case("Array<Int>", "[] => 0i, [..., _] => 1i, [_, ..., _] => 2i"),
        arm::UNREACHABLE,
    );
    rejects(
        &case(
            "Array<Bool>",
            "[..., true] => 1i, [false, ..., true] => 2i, _ => 3i",
        ),
        arm::UNREACHABLE,
    );
    accepts(&case(
        "Array<Bool>",
        "[..., true] => 1i, [false, ..., false] => 2i, _ => 3i",
    ));
}

#[test]
fn an_empty_rest_is_a_match_and_a_guarded_suffix_covers_nothing() {
    accepts(&case(
        "Array<Int>",
        "[first, ..., last] when first == last => 1i, [_, ...] => 2i, [] => 0i",
    ));
    rejects(
        &case(
            "Array<Int>",
            "[] => 0i, [..., last] when last == 0i => 1i, [_] => 2i, [_, _, ...] => 3i, [..., 1i] when false => 4i",
        ),
        arm::UNREACHABLE,
    );
    rejects(
        &case("Array<Int>", "[] => 0i, [_, ..., 0i] when true => 1i"),
        coverage::COMPLETE,
    );
}

#[test]
fn a_named_rest_in_the_middle_must_be_used_and_an_unnamed_one_need_not_be() {
    rejects(
        &case(
            "Array<Int>",
            "[first, ...middle, last] => first + last, _ => 0i",
        ),
        tero_rules::names::unused::BINDING,
    );
    accepts(&case(
        "Array<Int>",
        "[first, ..., last] => first + last, _ => 0i",
    ));
}

#[test]
fn array_rests_nest_and_mix_with_other_patterns() {
    accepts(&case(
        "Array<Array<Bool>>",
        "[] => 0i, [_] => 1i, [[], ..., _] => 2i, [[_, ...], ..., _] => 3i",
    ));
    let hole = rejects(
        &case(
            "Array<Array<Bool>>",
            "[] => 0i, [_] => 1i, [[], ..., [true, ...]] => 2i, [[_, ...], ..., _] => 3i",
        ),
        coverage::COMPLETE,
    );
    assert!(hole.message.contains("[[], []]"), "{}", hole.message);
    accepts(&case(
        "Array<Int>",
        "[0i, ..., 0i] | [1i, ...] | [..., 2i] => 1i, _ => 0i",
    ));
    accepts(
        "type Pair = { head: Array<Int>, tail: Array<Int> };
fn pick(x: Pair, y: Array<Int>) -> Int {
  return match x, y {
    Pair { head: [], ... }, [] => 0i,
    Pair { head: [..., last], tail: [first, ...] }, [_, ..., _] => last + first,
    Pair { ... }, _ => 1i,
  };
}
",
    );
}

#[test]
fn union_members_are_projected_before_variant_fields() {
    let decl = "type A = | First { count: Int } | Second;\ntype B = | Third;\n";
    let for_result = |arms| format!("{decl}{}", case("Result<Int, B | A>", arms));
    let good = for_result(
        "Result.Ok { value } => value, Result.Err { error: A.First { count } } => count, Result.Err { error: A.Second } => 2i, Result.Err { error: B as b } => match b { B.Third => 3i }",
    );
    inspect(&good, |_, plans| {
        let Decision::Switch {
            default: Some(err), ..
        } = &plans[0].tree
        else {
            panic!()
        };
        let Decision::Switch {
            cases,
            default: Some(other),
            ..
        } = &**err
        else {
            panic!()
        };
        let Decision::Switch { cases: inner, .. } = &cases[0].1 else {
            panic!()
        };
        let Decision::Arm { bindings, .. } = &inner[0].1 else {
            panic!()
        };
        assert_eq!(
            bindings[0].place.path,
            [
                Projection::VariantField {
                    variant: 1,
                    field: 0
                },
                Projection::UnionMember(0),
                Projection::VariantField {
                    variant: 0,
                    field: 0
                }
            ]
        );
        let Decision::Arm { bindings, .. } = &**other else {
            panic!()
        };
        assert_eq!(
            bindings[0].place.path.last(),
            Some(&Projection::UnionMember(1))
        );
    });
    let miss = rejects(
        &for_result("Result.Ok { ... } => 1i, Result.Err { error: A } => 2i"),
        coverage::COMPLETE,
    );
    assert!(miss.message.contains("Result.Err { error: B.Third }"));
    rejects(
        &for_result("Result.Ok { ... } => 0i, Result.Err { ... } => 1i"),
        coverage::IGNORED_FIELDS,
    );
    rejects(
        &for_result("Result.Ok { ... } => 0i, Result.Err { error: _ } => 1i"),
        coverage::IGNORED_FIELDS,
    );
    accepts(&for_result(
        "Result.Ok { ... } => 0i, Result.Err { error } => match error { A => 1i, B => 2i }",
    ));
}

#[test]
fn guards_run_only_after_bindings_and_resume_at_the_next_arm() {
    let source = case(
        "Array<String>",
        r#"["{user}@{domain}", ...rest] as all when user == domain => Array.length(rest) + Array.length(all), _ => 0i"#,
    );
    inspect(&source, |cx, plans| {
        let plan = plans[0];
        assert_eq!(
            plan.templates,
            [vec![
                TemplatePiece::Capture,
                TemplatePiece::Text("@".into()),
                TemplatePiece::Capture
            ]]
        );
        let Decision::Switch { cases, .. } = &plan.tree else {
            panic!()
        };
        assert_eq!(
            cases[0].0,
            Constructor::ArrayLength {
                length: 1,
                or_more: true
            }
        );
        let Decision::Test {
            test: Test::Template(0),
            place,
            then,
            ..
        } = &cases[0].1
        else {
            panic!()
        };
        assert_eq!(place.path, [Projection::ArrayItem(0)]);
        let Decision::Arm {
            guarded: true,
            bindings,
            otherwise: Some(next),
            ..
        } = &**then
        else {
            panic!()
        };
        assert_eq!(
            bindings
                .iter()
                .map(|b| cx.input.resolved.local(b.local).name.as_str())
                .collect::<Vec<_>>(),
            ["user", "domain", "rest", "all"]
        );
        for (i, binding) in bindings.iter().take(2).enumerate() {
            assert_eq!(
                binding.place.path,
                [
                    Projection::ArrayItem(0),
                    Projection::TemplateCapture {
                        template: 0,
                        capture: i as u32
                    }
                ]
            );
        }
        assert_eq!(
            bindings[2].place.path,
            [Projection::ArrayRest {
                skip_front: 1,
                skip_back: 0
            }]
        );
        assert!(bindings[3].place.path.is_empty());
        assert!(matches!(**next, Decision::Arm { arm: 1, .. }));
    });
    rejects(&case("Bool", "true when 1i => 0i, _ => 1i"), guard::BOOL);
    rejects(
        &case("Bool", "true when x => 0i, false => 1i"),
        guard::NO_COVERAGE,
    );
    rejects(&case("Bool", "true when x => 0i"), coverage::COMPLETE);
    rejects(
        "effect Flag { read() -> Bool; }\nneeds Flag\nfn pick(x: Bool) -> Int { return match x { true when Flag.read() => 0i, _ => 1i }; }",
        guard::EFFECTS,
    );
    rejects(
        "type E = | Bad;\nfails E\nfn read() -> Bool { fail E.Bad; }\nfails E\nfn pick(x: Bool) -> Int { return match x { true when try read() => 0i, _ => 1i }; }",
        guard::EFFECTS,
    );
}

#[test]
fn templates_form_languages_in_a_product() {
    let strings = |arms: &str| case("String", arms);
    accepts(&strings(
        r#""inv_7" => 1i, "inv_{n}" => String.length(n), _ => 0i"#,
    ));
    for shadow in [
        r#""inv_7" => 1i"#,
        r#""inv_" => 1i"#,
        r#""inv_{n}!" => String.length(n)"#,
    ] {
        rejects(
            &strings(&format!(
                r#""inv_{{n}}" => String.length(n), {shadow}, _ => 0i"#
            )),
            arm::UNREACHABLE,
        );
    }
    rejects(
        &strings(r#""{n}" => String.length(n)"#),
        matching::template::ALONE,
    );
    rejects(
        &strings(r#""{a}{b}" => String.length(a), _ => 0i"#),
        matching::template::SEPARATED,
    );
    let two = |arms: &str| {
        format!("fn pick(x: String, y: Bool) -> Int {{ return match x, y {{ {arms} }}; }}")
    };
    let prefix = r#""{a}雪{b}", true => String.length(a) + String.length(b), "雪{t}", false => String.length(t)"#;
    accepts(&two(&format!(
        r#"{prefix}, "x雪", false => 1i, _, _ => 0i"#
    )));
    rejects(
        &two(&format!(
            r#"{prefix}, "雪{{t}}", _ => String.length(t), _, _ => 0i"#
        )),
        arm::UNREACHABLE,
    );
    rejects(&two("_, true => 1i, _ => 0i"), matching::several::COUNT);
}

#[test]
fn recursive_types_stop_at_the_tested_depth() {
    let list = |arms| {
        format!(
            "type List<T> = | More {{ head: T, tail: List<T> }} | End;\n{}",
            case("List<Bool>", arms)
        )
    };
    accepts(&list(
        "List.End => 0i, List.More { tail: List.End, ... } => 1i, List.More { tail: List.More { ... }, ... } => 2i",
    ));
    let miss = rejects(
        &list("List.End => 0i, List.More { tail: List.End, ... } => 1i"),
        coverage::COMPLETE,
    );
    assert!(
        miss.message
            .contains("List.More { tail: List.More { ... }, ... }")
    );
    accepts(
        "type Void = | Loop { next: Void };\nfn f(v: Option<Void>) -> Int { return match v { Option.None => 0i }; }",
    );
    accepts(
        "type Tree = { next: Option<Tree> };\nfn f(t: Tree) -> Int { return match t { Tree { next: Option.None } => 0i, Tree { next: Option.Some { ... } } => 1i }; }",
    );
}

#[test]
fn usefulness_agrees_with_enumerating_every_three_arm_boolean_matrix() {
    inspect(&case("Bool", "true => 1i, false => 0i"), |cx, _| {
        let columns: Vec<_> = (0..2)
            .map(|scrutinee| Column {
                place: Place {
                    scrutinee,
                    path: vec![],
                },
                ty: Domain::Named(cx.b.bool, vec![]),
                predicates: vec![
                    Predicate::Is(Constructor::Bool(false)),
                    Predicate::Is(Constructor::Bool(true)),
                ],
            })
            .collect();
        let cells: Vec<_> = columns
            .iter()
            .map(|c| c.partition(&cx, &[], None))
            .collect();
        for mut seed in 0..18usize.pow(3) {
            let mut rows = vec![];
            let mut covered = [false; 4];
            let mut useful = vec![];
            for arm in 0..3 {
                let x = seed % 3;
                let y = seed / 3 % 3;
                let guarded = seed / 9 % 2 == 1;
                seed /= 18;
                let mut row = Row {
                    arm,
                    guarded,
                    ..Row::default()
                };
                if x < 2 {
                    row.conditions.push((0, x));
                }
                if y < 2 {
                    row.conditions.push((1, y));
                }
                rows.push(row);
                let mut reaches = false;
                for (value, seen) in covered.iter_mut().enumerate() {
                    if (x == 2 || x == value / 2) && (y == 2 || y == value % 2) {
                        reaches |= !*seen;
                        *seen |= !guarded;
                    }
                }
                useful.push(reaches);
            }
            let solution = matrix::solve(&columns, &cells, &rows, 3);
            assert_eq!(solution.useful, useful);
            assert_eq!(solution.missing.is_some(), covered.contains(&false));
            if let Some((_, w)) = solution.missing {
                assert!(!covered[w[0] * 2 + w[1]]);
            }
        }
    });
}

#[test]
fn alternative_specific_projections_share_one_local_in_a_let() {
    let source = "type Choice = | Left { value: Int } | Right { value: Int };\nfn pick(x: Choice) -> Int { let Choice.Left { value } | Choice.Right { value } = x; return value; }";
    inspect(source, |_, plans| {
        let Decision::Switch {
            cases,
            default: Some(right),
            ..
        } = &plans[0].tree
        else {
            panic!()
        };
        let Decision::Arm { bindings: a, .. } = &cases[0].1 else {
            panic!()
        };
        let Decision::Arm { bindings: b, .. } = &**right else {
            panic!()
        };
        assert_eq!(a[0].local, b[0].local);
        assert_eq!(
            a[0].place.path,
            [Projection::VariantField {
                variant: 0,
                field: 0
            }]
        );
        assert_eq!(
            b[0].place.path,
            [Projection::VariantField {
                variant: 1,
                field: 0
            }]
        );
    });
}

#[test]
fn positions_include_the_scrutinee_variant_and_field() {
    let decl = "type Side = | A | B;\ntype Boxed = | Left { item: Side } | Right { item: Side };\n";
    let pair = |arms: &str| {
        format!("{decl}fn pick(x: Boxed, y: Side) -> Bool {{ return match x, y {{ {arms} }}; }}")
    };
    accepts(&pair(
        "Boxed.Left { item }, Side.A => item == y, Boxed.Left { ... }, Side.B => false, Boxed.Right { item: Side.A }, Side.A | Side.B => true, Boxed.Right { item: Side.B }, Side.A | Side.B => false",
    ));
    rejects(
        &pair(
            "Boxed.Left { item }, Side.A => item == y, Boxed.Left { item: Side.A }, Side.B => false, Boxed.Right { ... }, Side.A | Side.B => true",
        ),
        coverage::SOLE_NAME,
    );
}

#[test]
fn guarded_alternatives_try_the_guard_only_once() {
    inspect(
        &case("Int", "..=2i | 0i.. when x == 1i => 1i, _ => 0i"),
        |_, plans| {
            let Decision::Test {
                then, otherwise, ..
            } = &plans[0].tree
            else {
                panic!()
            };
            for leaf in [then, otherwise] {
                let Decision::Arm {
                    guarded: true,
                    otherwise: Some(next),
                    ..
                } = &**leaf
                else {
                    panic!()
                };
                assert!(matches!(**next, Decision::Arm { arm: 1, .. }));
            }
        },
    );
}

#[test]
fn final_states_are_a_subset_of_the_original_variant_indices() {
    inspect(
        "type State = | Running | Failed | Done;\nfn pick(x: State) -> Int { return match x { State.Running => 0i, State.Failed => 1i, State.Done => 2i }; }",
        |cx, plans| {
            let column = Column {
                place: Place {
                    scrutinee: 0,
                    path: vec![],
                },
                ty: cx.domain(plans[0].scrutinees[0]).unwrap(),
                predicates: (0..3)
                    .map(|i| Predicate::Is(Constructor::Variant(i)))
                    .collect(),
            };
            let cells = column.partition(&cx, &[], Some(&[1, 2]));
            let rows: Vec<_> = (0..3)
                .map(|i| Row {
                    arm: i,
                    conditions: vec![(0, i as usize)],
                    ..Row::default()
                })
                .collect();
            let result = matrix::solve(&[column], &[cells], &rows, 3);
            assert_eq!(result.useful, [false, true, true]);
            assert!(result.missing.is_none());
        },
    );
}

#[test]
fn template_intersections_agree_with_literal_and_substring_oracles() {
    use TemplatePiece::{Capture, Text};
    let patterns = vec![
        vec![Text("a".into()), Capture],
        vec![Capture, Text("b".into())],
        vec![Capture, Text("ab".into()), Capture],
        vec![Text("a".into()), Capture, Text("a".into())],
        vec![Text("aab".into())],
    ];
    let mask = |s: &str| {
        vec![
            s.starts_with('a'),
            s.ends_with('b'),
            s.contains("ab"),
            s.len() >= 2 && s.starts_with('a') && s.ends_with('a'),
            s == "aab",
        ]
    };
    let cells = strings::partition(&patterns);
    for (text, membership) in &cells {
        assert_eq!(mask(text), *membership);
    }
    for n in 0..=6 {
        for mut code in 0..3usize.pow(n) {
            let text: String = (0..n)
                .map(|_| {
                    let ch = ['a', 'b', 'x'][code % 3];
                    code /= 3;
                    ch
                })
                .collect();
            assert!(cells.iter().any(|(_, bits)| *bits == mask(&text)), "{text}");
        }
    }
}

#[test]
fn literals_and_ranges_keep_source_order_and_project_after_the_tag() {
    inspect(
        &case(
            "Option<Int>",
            "Option.Some { value: -3i..=2i } => 1i, Option.Some { value: 3i } => 2i, Option.Some { ... } => 3i, Option.None => 4i",
        ),
        |_, plans| {
            let Decision::Switch { cases, .. } = &plans[0].tree else {
                panic!()
            };
            assert_eq!(cases[0].0, Constructor::Variant(0));
            let Decision::Test {
                place,
                test,
                otherwise,
                ..
            } = &cases[0].1
            else {
                panic!()
            };
            assert_eq!(
                place.path,
                [Projection::VariantField {
                    variant: 0,
                    field: 0
                }]
            );
            assert_eq!(test, &Test::IntRange { low: -3, high: 2 });
            assert!(matches!(
                **otherwise,
                Decision::Test {
                    test: Test::Equal(tero_base::Value::Int(3)),
                    ..
                }
            ));
        },
    );
    inspect(&case("Date", "@2026-01-01 => 1i, _ => 0i"), |_, plans| {
        assert!(matches!(
            plans[0].tree,
            Decision::Test {
                test: Test::Equal(tero_base::Value::Time(_)),
                ..
            }
        ));
    });
}

#[path = "scale.rs"]
mod scale;
