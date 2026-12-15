use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Stop, compile};

fn project(main: &str, case: &str) -> VirtualProject {
    VirtualProject::new()
        .with_file(
            "project.tero",
            include_str!("../../../programs/hello/project.tero"),
        )
        .with_file(
            "app/mod.tero",
            include_str!("../../../programs/hello/app/mod.tero"),
        )
        .with_file("app/main.tero", main)
        .with_file("app/case.tero", case)
}

const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";

fn run(main: &str, case: &str) -> Vec<String> {
    run_until(main, case, Stop::AfterCheck)
}

fn run_until(main: &str, case: &str, stop: Stop) -> Vec<String> {
    let compilation = compile(&project(main, case), BuildMode::Program, stop);
    compilation
        .diagnostics
        .iter()
        .map(|d| {
            let kind = match d.code {
                Code::Rule(_) => "",
                Code::Undecided(_) => " undecided",
                Code::Unsupported(_) => " unsupported",
                Code::NotImplemented(_) => " not-implemented",
            };
            let rule = d.rule_id().map_or("none".to_string(), |r| r.to_string());
            let file = compilation.sources.get(d.span.file);
            let before = &file.text[..d.span.start as usize];
            let line = before.matches('\n').count() + 1;
            format!("{rule}{kind} {}:{line}", file.path)
        })
        .collect()
}

fn rejects_with(main: &str, case: &str, expected: &[&str]) {
    let found = run(main, case);
    assert_eq!(found, expected, "{case}");
}

fn rejects(case: &str, expected: &[&str]) {
    rejects_with(MAIN, case, expected);
}

fn accepts(case: &str) {
    rejects_with(MAIN, case, &[]);
}

use tero_ast::{NodeIdGen, Program};
use tero_base::Diagnostics;
use tero_check::CheckInput;

fn typed_program(main: &str, case: &str) -> (tero_types::TypedProgram, tero_resolve::Resolved) {
    let mode = BuildMode::Program;
    let sources = tero_driver::sources_for(&project(main, case), mode);
    let mut diagnostics = Diagnostics::new();
    let mut ids = NodeIdGen::default();
    let mut files = Vec::new();
    for file in sources.files() {
        if matches!(
            file.origin,
            tero_base::Origin::Missing | tero_base::Origin::Excluded
        ) {
            continue;
        }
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
    let typed = tero_check::check(&input, &mut diagnostics);
    let rules: Vec<_> = diagnostics
        .into_vec()
        .into_iter()
        .filter(|d| !matches!(d.code, Code::NotImplemented(_)))
        .collect();
    assert!(rules.is_empty(), "{rules:#?}");
    (typed, resolved)
}

fn reachable_names(main: &str, case: &str) -> Vec<String> {
    let (typed, resolved) = typed_program(main, case);
    typed
        .reachable
        .iter()
        .map(|instance| resolved.defs[instance.def.0 as usize].name.clone())
        .collect()
}

#[test]
fn a_block_that_ends_with_a_unit_call_gives_no_value_for_an_int() {
    rejects(
        "fn tick() -> Unit { let _ = 0i; }\nfn broken() -> Int { tick(); }\n",
        &["[bindings.block.value] app/case.tero:2"],
    );
    accepts("fn tick() -> Unit { let _ = 0i; }\nfn fine() -> Unit { tick(); }\n");
}

#[test]
fn a_never_function_cannot_end_normally() {
    rejects(
        "fn impossible() -> Never { let _ = 0i; }\nfn broken() -> Int { return impossible(); }\n",
        &["[functions.body.return_type] app/case.tero:1"],
    );
    accepts("type Stop = | Halt;\nfails Stop\nfn impossible() -> Never { fail Stop.Halt; }\n");
}

#[test]
fn unary_minus_in_a_function_value_is_checked_with_the_type_its_context_gives() {
    rejects(
        "fn broken(items: Array<Bool>) -> Array<Bool> {\n  return Array.map(items, (x) => -x);\n}\n",
        &["[expressions.arithmetic.operators] app/case.tero:2"],
    );
    accepts(
        "fn fine(items: Array<Int>) -> Array<Int> {\n  return Array.map(items, (x) => -x);\n}\n",
    );
}
#[test]
fn arithmetic_in_a_function_value_is_checked_with_the_type_its_context_gives() {
    rejects(
        "fn broken(items: Array<Bool>) -> Array<Bool> {\n  return Array.map(items, (x) => x * x);\n}\n",
        &["[expressions.arithmetic.operators] app/case.tero:2"],
    );
    rejects(
        "fn broken(items: Array<String>) -> Array<String> {\n  return Array.map(items, (x) => x + x);\n}\n",
        &["[expressions.arithmetic.strings] app/case.tero:2"],
    );
    accepts(
        "fn fine(items: Array<Int>) -> Array<Int> {\n  return Array.map(items, (x) => x * x);\n}\n",
    );
}
#[test]
fn ordering_in_a_function_value_is_checked_with_the_type_its_context_gives() {
    rejects(
        "fn broken(items: Array<Bool>) -> Array<Bool> {\n  return Array.map(items, (x) => x > x);\n}\n",
        &["[expressions.comparison.ordering] app/case.tero:2"],
    );
    accepts(
        "fn fine(items: Array<Int>) -> Array<Bool> {\n  return Array.map(items, (x) => x > x);\n}\n",
    );
}
#[test]
fn equality_in_a_function_value_is_checked_with_the_type_its_context_gives() {
    rejects(
        "fn broken(items: Array<(Int) => Int>) -> Array<Bool> {\n  return Array.map(items, (x) => x == x);\n}\n",
        &["[expressions.comparison.functions] app/case.tero:2"],
    );
    rejects(
        "type Run = { run: () => Int };\nfn broken(items: Array<Run>) -> Array<Bool> {\n  return Array.map(items, (x) => x == x);\n}\n",
        &["[expressions.comparison.function_fields] app/case.tero:3"],
    );
    rejects(
        "type Run = { run: () => Int };\nfn broken(items: Array<Run>) -> Array<Bool> {\n  return Array.map(items, (x) => [x] == [x]);\n}\n",
        &["[expressions.comparison.function_fields] app/case.tero:3"],
    );
    accepts(
        "fn fine(items: Array<Int>) -> Array<Bool> {\n  return Array.map(items, (x) => x == x);\n}\n",
    );
}
#[test]
fn interpolation_in_a_function_value_is_checked_with_the_type_its_context_gives() {
    rejects(
        "fn broken(items: Array<Unit>) -> Array<String> {\n  return Array.map(items, (x) => \"{x}\");\n}\n",
        &["[lexical.interpolation.not_printable] app/case.tero:2"],
    );
    accepts(
        "fn fine(items: Array<Int>) -> Array<String> {\n  return Array.map(items, (x) => \"{x}\");\n}\n",
    );
}
#[test]
fn a_field_read_on_a_parameter_that_only_a_later_call_gives_is_a_function_value_error() {
    rejects(
        "type Box = { size: Int };\nfn broken() -> Int {\n  let size_of = (b) => b.size;\n  return size_of(Box { size: 1i });\n}\n",
        &["[expressions.function.inference_fails] app/case.tero:3"],
    );
}
#[test]
fn a_map_key_or_set_item_in_a_function_value_is_checked_with_the_type_its_context_gives() {
    rejects(
        "type Run = { run: () => Int };\nfn broken(items: Array<Run>) -> Int {\n  let _ = Array.map(items, (k) => #{ k: 1i });\n  return 0i;\n}\n",
        &["[types.map.key] app/case.tero:3"],
    );
    rejects(
        "type Run = { run: () => Int };\nfn broken(items: Array<Run>) -> Int {\n  let _ = Array.map(items, (k) => #[k]);\n  return 0i;\n}\n",
        &["[types.map.key] app/case.tero:3"],
    );
    accepts(
        "fn fine(items: Array<Int>) -> Array<Set<Int>> {\n  return Array.map(items, (k) => #[k]);\n}\n",
    );
}
#[test]
fn a_binding_over_an_or_pattern_of_two_members_keeps_the_whole_union() {
    rejects(
        "type A = | One;\ntype B = | Two;\nfn broken(r: Result<Int, A | B>) -> Int {\n  return match r {\n    Result.Ok { value } => value,\n    Result.Err { error: A.One | B.Two as e } => match e { A.One => 0i },\n  };\n}\n",
        &["[matching.coverage.complete] app/case.tero:6"],
    );
    accepts(
        "type A = | One;\ntype B = | Two;\nfn fine(r: Result<Int, A | B>) -> Int {\n  return match r {\n    Result.Ok { value } => value,\n    Result.Err { error: A.One | B.Two as e } => match e { A.One => 0i, B.Two => 1i },\n  };\n}\n",
    );
    accepts(
        "type A = | One | Three;\ntype B = | Two;\nfn fine(r: Result<Int, A | B>) -> Int {\n  return match r {\n    Result.Ok { value } => value,\n    Result.Err { error: A.One | A.Three as e } => match e { A.One => 0i, A.Three => 1i },\n    Result.Err { error: B.Two } => 2i,\n  };\n}\n",
    );
}
#[test]
fn a_binding_on_a_time_literal_pattern_keeps_its_type() {
    rejects(
        "fn broken(d: Date) -> Int {\n  return match d {\n    @2026-01-01 as x => match x { @2026-01-02 => 1i },\n    _ => 0i,\n  };\n}\n",
        &["[matching.coverage.complete] app/case.tero:3"],
    );
    accepts(
        "fn fine(d: Date) -> Int {\n  return match d {\n    @2026-01-01 as x => x.year,\n    _ => 0i,\n  };\n}\n",
    );
    rejects(
        "fn broken(d: Date) -> Int {\n  return match d {\n    @2026-01-01T10:00:00Z => 1i,\n    _ => 0i,\n  };\n}\n",
        &["[types.subtype.none] app/case.tero:3"],
    );
}
#[test]
fn equality_on_an_expanding_recursive_generic_type_terminates() {
    accepts(
        "type Nest<T> = | End | Next { item: T, tail: Nest<Array<T>> };\nfn same(x: Nest<Int>) -> Bool { return x == x; }\n",
    );
    rejects(
        "type Nest<T> = | End | Next { item: T, tail: Nest<Array<T>> };\nfn same(x: Nest<() => Int>) -> Bool { return x == x; }\n",
        &["[expressions.comparison.function_fields] app/case.tero:2"],
    );
    rejects(
        "type Even<T> = | Zero | Two { item: T, rest: Odd<Array<T>> };\ntype Odd<T> = | One { item: T, rest: Even<Array<T>> };\nfn same(x: Even<() => Int>) -> Bool { return x == x; }\n",
        &["[expressions.comparison.function_fields] app/case.tero:3"],
    );
    rejects_with(
        "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n",
        "type Nest<T> = | End | Next { item: T, tail: Nest<Array<T>> };\nfn same<T>(x: Nest<T>) -> Bool { return x == x; }\nfn bad(f: Nest<() => Int>) -> Bool { return same(f); }\n",
        &["[types.generic.equality] app/case.tero:3"],
    );
    accepts(
        "type Nest<T> = | End | Next { item: T, tail: Nest<Array<T>> };\ntype Keyed = { keys: Set<Nest<Int>> };\n",
    );
}
#[test]
fn a_nested_pipe_keeps_the_outer_input_for_the_outer_placeholder() {
    rejects(
        "fn broken() -> Int {\n  return true |> Int.max(1i |> Int.abs(%) |> Int.abs(%), %) |> Int.abs(%);\n}\n",
        &["[types.subtype.none] app/case.tero:2"],
    );
    accepts(
        "fn fine() -> Int {\n  return 3i |> Int.max(1i |> Int.abs(%) |> Int.abs(%), %) |> Int.abs(%);\n}\n",
    );
}
#[test]
fn a_nonzero_of_a_non_number_through_a_call_breaks_the_rule() {
    rejects(
        "let invalid = NonZero.from(\"hello\");\n",
        &["[types.nonzero.args] app/case.tero:1"],
    );
    rejects(
        "fn broken() -> Int {\n  let _ = NonZero.from(\"hello\");\n  return 0i;\n}\n",
        &["[types.nonzero.args] app/case.tero:2"],
    );
    rejects(
        "type Divisor<T> = { value: NonZero<T> };\nfn divisor<T>(item: T) -> Option<Divisor<T>> {\n  let _ = item;\n  return Option.None;\n}\nfn broken() -> Int {\n  let _ = divisor(\"hello\");\n  return 0i;\n}\n",
        &["[types.nonzero.args] app/case.tero:7"],
    );
    accepts(
        "let valid = NonZero.from(3i);\nfn fine() -> Int {\n  let _ = NonZero.from(2.5d);\n  return 0i;\n}\n",
    );
    rejects(
        "fn broken() -> Int {\n  let _ = NonZero.from(2.5f);\n  return 0i;\n}\n",
        &["[types.nonzero.args] app/case.tero:2"],
    );
}
#[test]
fn a_finite_generic_specialisation_is_accepted_and_an_unbounded_one_is_unsupported() {
    let finite = "fn f<T>(_: T, done: Bool) -> Int {\n  return match done { true => 0i, false => f([1i], true) };\n}\nfn main() -> ExitCode {\n  let _ = f(1i, false);\n  return ExitCode.Success;\n}\n";
    assert_eq!(
        run_until(finite, "", Stop::AfterLower),
        Vec::<String>::new()
    );
    let growing = "fn grow<T>(x: T, n: Int) -> Int {\n  return match n { 0i => 0i, _ => grow([x], 0i) };\n}\nfn main() -> ExitCode {\n  let _ = grow(1i, 1i);\n  return ExitCode.Success;\n}\n";
    assert_eq!(
        run_until(growing, "", Stop::AfterCheck),
        ["[modules.program.specialise] unsupported app/main.tero:2"]
    );
    let mutual = "fn ping<T>(x: T, n: Int) -> Int {\n  return match n { 0i => 0i, _ => pong([x], 0i) };\n}\nfn pong<T>(x: T, n: Int) -> Int {\n  return ping(x, n);\n}\nfn main() -> ExitCode {\n  let _ = ping(1i, 1i);\n  return ExitCode.Success;\n}\n";
    assert_eq!(
        run_until(mutual, "", Stop::AfterCheck),
        ["[modules.program.specialise] unsupported app/main.tero:2"]
    );
    let same = "fn same<T>(x: T, n: Int) -> Int {\n  return match n { 0i => 0i, _ => same(x, 0i) };\n}\nfn main() -> ExitCode {\n  let _ = same(1i, 1i);\n  return ExitCode.Success;\n}\n";
    assert_eq!(run_until(same, "", Stop::AfterLower), Vec::<String>::new());
}
#[test]
fn a_map_key_or_set_item_type_declared_later_is_checked() {
    rejects(
        "type Index = { keys: Set<Key> };\ntype Key = { run: () => Int };\n",
        &["[types.map.key] app/case.tero:1"],
    );
    rejects(
        "type Index = { entries: Map<Key, Int> };\ntype Key = | Run { run: () => Int };\n",
        &["[types.map.key] app/case.tero:1"],
    );
    rejects(
        "type Index = { entries: Map<Outer, Int> };\ntype Outer = { inner: Inner };\ntype Inner = { run: () => Int };\n",
        &["[types.map.key] app/case.tero:1"],
    );
    accepts("type Index = { keys: Set<Key> };\ntype Key = { name: String };\n");
    rejects(
        "type Key = { run: () => Int };\ntype Index = { keys: Set<Key> };\n",
        &["[types.map.key] app/case.tero:2"],
    );
}
#[test]
fn a_nonzero_of_a_non_number_through_a_generic_type_breaks_the_rule() {
    rejects(
        "type Divisor<T> = { value: NonZero<T> };\ntype Holder = { divisor: Divisor<String> };\n",
        &["[types.nonzero.args] app/case.tero:2"],
    );
    rejects(
        "type Holder = { divisor: Divisor<String> };\ntype Divisor<T> = { value: NonZero<T> };\n",
        &["[types.nonzero.args] app/case.tero:1"],
    );
    rejects(
        "type Divisor<T> = { value: NonZero<T> };\ntype Pair<T> = { divisor: Divisor<T>, other: Array<T> };\ntype Holder = { pair: Pair<Bool> };\n",
        &["[types.nonzero.args] app/case.tero:3"],
    );
    accepts("type Divisor<T> = { value: NonZero<T> };\ntype Holder = { divisor: Divisor<Int> };\n");
}
#[test]
fn a_duration_constant_that_does_not_fit_its_fields_is_a_compile_time_failure() {
    rejects(
        "let big = Duration.add(Duration.nanoseconds(9_223_372_036_854_775_807i), Duration.nanoseconds(1i));\nlet opposite = Duration.negated(big);\n",
        &["[bindings.constant.compile_time] app/case.tero:1"],
    );
    rejects(
        "let nearly = Duration.negated(Duration.nanoseconds(9_223_372_036_854_775_807i));\nlet smallest = Duration.subtract(nearly, Duration.nanoseconds(1i));\nlet opposite = Duration.negated(smallest);\n",
        &["[bindings.constant.compile_time] app/case.tero:3"],
    );
    accepts(
        "let one = Duration.add(Duration.nanoseconds(4_000_000_000_000_000_000i), Duration.nanoseconds(4_000_000_000_000_000_000i));\nlet opposite = Duration.negated(one);\n",
    );
}
#[test]
fn a_let_pattern_is_judged_by_the_matching_pass_not_by_its_syntax() {
    accepts(
        "fn pick(n: Int) -> Int {\n  let -9_223_372_036_854_775_808i..=9_223_372_036_854_775_807i = n;\n  return 0i;\n}\n",
    );
    accepts(
        "fn pick(r: Result<Int, Never>) -> Int {\n  let Result.Ok { value } = r;\n  return value;\n}\n",
    );
    rejects(
        "fn pick(o: Option<Int>) -> Int {\n  let Option.Some { value } = o;\n  return value;\n}\n",
        &["[bindings.let.pattern] app/case.tero:2"],
    );
    rejects(
        "fn pick(n: Int) -> Int {\n  let 0i..=9i = n;\n  return 0i;\n}\n",
        &["[bindings.let.pattern] app/case.tero:2"],
    );
    rejects(
        "fn pick(flag: Bool) -> Int {\n  let true = flag;\n  return 0i;\n}\n",
        &["[bindings.let.pattern] app/case.tero:2"],
    );
}
#[test]
fn a_handler_reached_only_through_a_handler_group_is_reachable() {
    let main = "fn main() -> ExitCode {\n  with both();\n  let _ = Log.size() + Mail.count();\n  return ExitCode.Success;\n}\n";
    let case = "effect Log {\n  size() -> Int;\n}\n\neffect Mail {\n  count() -> Int;\n}\n\nhandler log_one() -> Log {\n  size() {\n    return 1i;\n  }\n}\n\nhandler mail_one() -> Mail {\n  count() {\n    return 1i;\n  }\n}\n\nhandler both() {\n  with log_one();\n  with mail_one();\n}\n";
    let names = reachable_names(main, case);
    for expected in ["main", "both", "log_one", "mail_one"] {
        assert!(
            names.iter().any(|name| name == expected),
            "{expected} in {names:?}"
        );
    }
}
#[test]
fn a_field_read_in_a_constant_breaks_the_value_rule_once_and_an_operator_or_an_interpolation_does_not()
 {
    rejects(
        "type Pair = { left: Int };\nlet pair = Pair { left: 1i };\nlet left = pair.left;\n",
        &["[bindings.constant.value] app/case.tero:3"],
    );
    accepts(
        "type Pair = { left: Int };\nlet pair = Pair { left: 1i };\nlet size = [1i] |> Array.length(%) |> Int.abs(%);\nlet text = \"plain\";\nlet total = 1i + 2i + 3i;\nlet low = -1i;\nlet flag = not true;\nlet name = \"a\";\nlet greeting = \"hello {name}\";\nlet sized = Int.abs(1i + 2i);\n",
    );
}

#[test]
fn an_exact_decimal_result_beyond_28_digits_stops_the_program_at_compile_time() {
    rejects(
        "let sum = Decimal.sum([999_999_999_999_999_999_999_999_999.9d, 0.15d]);\n",
        &["[bindings.constant.compile_time] app/case.tero:1"],
    );
}
#[test]
fn a_type_mismatch_cites_the_rule_that_says_what_was_broken() {
    rejects(
        "fn pick(n: Int) -> Bool {\n  return match n {\n    1i => true,\n    _ => 3i,\n  };\n}\n",
        &["[matching.arm.type] app/case.tero:4"],
    );
    rejects(
        "fn pick(n: Int) -> Bool {\n  return match n {\n    1i => 2i,\n    _ => 3i,\n  };\n}\n",
        &[
            "[types.literal.type] app/case.tero:3",
            "[types.literal.type] app/case.tero:4",
        ],
    );
    rejects(
        "fn pick() -> Array<Int> {\n  return [1i, \"a\"];\n}\n",
        &["[types.collection.items] app/case.tero:2"],
    );
    rejects(
        "fn pick() -> Array<Int> {\n  return [\"a\"];\n}\n",
        &["[types.literal.type] app/case.tero:2"],
    );
    rejects(
        "fn pick() -> Map<String, Int> {\n  return #{ \"a\": 1i, \"b\": \"x\" };\n}\n",
        &["[types.collection.items] app/case.tero:2"],
    );
    rejects(
        "fn pick(xs: Array<Int>) -> Array<Int> {\n  return Array.sort(xs, (a, b) => a < b);\n}\n",
        &["[prelude.ordering.compare] app/case.tero:2"],
    );
    rejects(
        "fn pick() -> Ordering {\n  return 1i;\n}\n",
        &["[types.subtype.none] app/case.tero:2"],
    );
}
#[test]
fn rules_without_an_earlier_direct_test_are_broken_through_the_real_driver() {
    rejects(
        "type Money = Decimal;\n",
        &["[types.alias.none] app/case.tero:1"],
    );
    rejects(
        "type Stage =\n  | Gentle\n  | Firm;\nfn pick(stage: Stage.Gentle) -> Int {\n  let _ = stage;\n  return 0i;\n}\n",
        &["[types.sum.variant.notype] app/case.tero:4"],
    );
    rejects(
        "fn first(a: Array<Int>) -> Int {\n  return a[0i];\n}\n",
        &["[expressions.form.no_index] app/case.tero:2"],
    );
    rejects(
        "fn rest(a: Int, b: Int) -> Int {\n  return a % b;\n}\n",
        &["[expressions.arithmetic.no_remainder] app/case.tero:2"],
    );
    rejects(
        "fn pick() -> Int {\n  let f = (x: Int) => x;\n  return f(1i);\n}\n",
        &["[expressions.function.inferred] app/case.tero:2"],
    );
    rejects(
        "fn pick() -> Int {\n  fn inner() -> Int { return 1i; }\n  return 0i;\n}\n",
        &["[functions.declaration.nested] app/case.tero:2"],
    );
    rejects(
        "fn pick(x) -> Int {\n  return 0i;\n}\n",
        &["[functions.declaration.annotated] app/case.tero:1"],
    );
    rejects(
        "fn pick() -> Unit {\n  return ();\n}\n",
        &["[bindings.block.unit] app/case.tero:2"],
    );
}

#[test]
fn an_ill_typed_body_is_rejected_even_when_nothing_calls_it() {
    rejects(
        "fn never_used() -> Int {\n  return true;\n}\n",
        &["[types.literal.type] app/case.tero:2"],
    );
}

#[test]
fn nonzero_and_brand_arithmetic_follow_their_form_rules() {
    accepts("fn nz() -> Option<NonZero<Int>> {\n  return NonZero.from(3i);\n}\n");
    rejects(
        "fn nz() -> NonZero<Int> {\n  return NonZero.from(3i);\n}\n",
        &["[types.subtype.none] app/case.tero:2"],
    );
    accepts("type Cents = brand Int;\nfn add(a: Cents, b: Cents) -> Cents {\n  return a + b;\n}\n");
    rejects(
        "type Cents = brand Int;\nfn add(a: Cents, b: Int) -> Cents {\n  return a + b;\n}\n",
        &["[expressions.arithmetic.same_type] app/case.tero:3"],
    );
}
