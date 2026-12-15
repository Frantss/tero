mod support;

use support::{check_source, rejects};
use tero_types::Ty;

#[test]
fn reachability_follows_calls_from_main() {
    let outcome = check_source(
        "fn leaf() -> Int {\n  return 1i;\n}\n\nfn unused() -> Int {\n  return 2i;\n}\n\nfn middle() -> Int {\n  return leaf();\n}\n\nfn main() -> ExitCode {\n  let value = middle();\n  return ExitCode.Success;\n}\n",
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let names: Vec<&str> = outcome
        .typed
        .reachable
        .iter()
        .map(|instance| outcome.resolved.defs[instance.def.0 as usize].name.as_str())
        .collect();
    assert_eq!(names, ["main", "middle", "leaf"]);
}

#[test]
fn reachability_includes_generic_instances_with_their_arguments() {
    let outcome = check_source(
        "fn pair<T>(value: T) -> Array<T> {\n  return [value];\n}\n\nfn main() -> ExitCode {\n  let a = pair(1i);\n  let b = pair(true);\n  return ExitCode.Success;\n}\n",
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let pairs: Vec<_> = outcome
        .typed
        .reachable
        .iter()
        .filter(|instance| outcome.resolved.defs[instance.def.0 as usize].name == "pair")
        .collect();
    assert_eq!(pairs.len(), 2);
    assert!(pairs.iter().all(|instance| instance.type_args.len() == 1));
}

#[test]
fn reachability_goes_through_a_generic_caller() {
    let outcome = check_source(
        "fn inner<T>(value: T) -> T {\n  return value;\n}\n\nfn outer<U>(value: U) -> U {\n  return inner(value);\n}\n\nfn main() -> ExitCode {\n  let a = outer(1i);\n  return ExitCode.Success;\n}\n",
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let int = outcome.typed.builtins.unwrap().int;
    let inner = outcome
        .typed
        .reachable
        .iter()
        .find(|instance| outcome.resolved.defs[instance.def.0 as usize].name == "inner")
        .expect("inner is reachable");
    assert!(matches!(
        outcome.typed.types.get(inner.type_args[0]),
        Ty::Named { def, .. } if *def == int
    ));
}

#[test]
fn handlers_put_in_place_are_reachable() {
    let outcome = check_source(
        "effect Log {\n  size() -> Int;\n}\n\nhandler fixed_log() -> Log {\n  size() {\n    return 1i;\n  }\n}\n\nfn main() -> ExitCode {\n  with fixed_log();\n  let _ = Log.size();\n  return ExitCode.Success;\n}\n",
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    assert!(
        outcome
            .typed
            .reachable
            .iter()
            .any(|instance| outcome.resolved.defs[instance.def.0 as usize].name == "fixed_log")
    );
}

#[test]
fn expanding_polymorphic_recursion_is_unsupported() {
    rejects(
        "fn grow<T>(value: T, depth: Int) -> Int {\n  return match depth {\n    0i => 0i,\n    _ => grow([value], depth - 1i),\n  };\n}\n\nfn main() -> ExitCode {\n  let result = grow(1i, 3i);\n  return ExitCode.Success;\n}\n",
        &["modules.program.specialise unsupported"],
    );
}

#[test]
fn ordinary_polymorphic_recursion_is_fine() {
    let outcome = check_source(
        "fn count<T>(items: Array<T>, total: Int) -> Int {\n  return match items {\n    [first, ...rest] => count(rest, total + 1i),\n    [] => total,\n  };\n}\n\nfn main() -> ExitCode {\n  let result = count([1i], 0i);\n  return ExitCode.Success;\n}\n",
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
}

#[test]
fn a_breach_is_reported_at_an_unreachable_use() {
    rejects(
        "fn same<T>(first: T, second: T) -> Bool {\n  return first == second;\n}\n\nfn unreachable(check: (Int) => Bool) -> Bool {\n  return same(check, check);\n}\n\nfn main() -> ExitCode {\n  return ExitCode.Success;\n}\n",
        &["types.generic.equality"],
    );
}

#[test]
fn failure_type_parameters_must_be_filled_with_sum_types() {
    let generic = "fails E\nfn run<E>(failure: E) -> Int {\n  fail failure;\n}\n";
    rejects(
        &format!(
            "{generic}\nfn use_int() -> Int {{\n  return catch_it();\n}}\n\nfn catch_it() -> Int {{\n  return 1i;\n}}\n\nfn broken(value: Int) -> Int {{\n  let outcome = catch run(value);\n  return 1i;\n}}\n"
        ),
        &["failures.generic.fill"],
    );
    let ok = format!(
        "type Problem =\n  | Bad;\n\n{generic}\nfn broken() -> Int {{\n  let outcome = catch run(Problem.Bad);\n  return 1i;\n}}\n"
    );
    support::accepts(&ok);
}

#[test]
fn filling_a_failure_type_parameter_with_a_union_breaks_the_rule() {
    rejects(
        "type A =\n  | One;\n\ntype B =\n  | Two;\n\nfails E\nfn run<E>(result: Result<Int, E>) -> Int {\n  return match result {\n    Result.Ok { value } => value,\n    Result.Err { error } => fail error,\n  };\n}\n\nfn broken(outcome: Result<Int, A | B>) -> Int {\n  let a = catch run(outcome);\n  return 1i;\n}\n",
        &["failures.generic.union"],
    );
}

#[test]
fn array_contains_cannot_compare_functions() {
    rejects(
        "fn bad(checks: Array<(Int) => Bool>, check: (Int) => Bool) -> Bool {\n  return Array.contains(checks, check);\n}\n",
        &["prelude.array.equality"],
    );
    support::accepts(
        "fn good(items: Array<Int>) -> Bool {\n  return Array.contains(items, 1i);\n}\n",
    );
}

#[test]
fn maps_cannot_have_function_keys_through_library_calls() {
    rejects(
        "fn bad(check: (Int) => Bool) -> Int {\n  let map = Map.empty<(Int) => Bool, Int>();\n  return 1i;\n}\n",
        &["types.map.key"],
    );
}

const JSON_LIBRARY: &str = "type Json;\n\nfails JsonFailure\nfn Json.to_value<T>(json: Json) -> T;\n\ntype JsonFailure =\n  | Mismatch;\n";

#[test]
fn json_decoding_cannot_fill_t_with_a_foreign_opaque_type() {
    let library = [(
        tero_library::StdModule::Json,
        "@tero/json/codec.tero",
        JSON_LIBRARY,
    )];
    let invoices = "opaque type Secret = { code: String };\n";
    let good = "type Plain = { code: String };\n\nfails JsonFailure\nfn read(json: Json) -> Plain {\n  return try Json.to_value(json);\n}\n";
    let bad = "type Wrapper = { secret: Secret };\n\nfails JsonFailure\nfn read(json: Json) -> Wrapper {\n  return try Json.to_value(json);\n}\n";
    let outcome = support::check_with_library(
        &[("billing/a.tero", invoices), ("app/b.tero", good)],
        &library,
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let outcome = support::check_with_library(
        &[("billing/a.tero", invoices), ("app/b.tero", bad)],
        &library,
    );
    assert_eq!(
        outcome.rules(),
        ["[json.codec.opaque]"],
        "{}",
        outcome.render()
    );
    let own = "opaque type Secret = { code: String };\ntype Wrapper = { secret: Secret };\n\nfails JsonFailure\nfn read(json: Json) -> Wrapper {\n  return try Json.to_value(json);\n}\n";
    let outcome = support::check_with_library(&[("app/b.tero", own)], &library);
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
}
