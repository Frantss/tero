mod runtime;

use runtime::run;

const HEAD: &str = "from \"@tero/host\" import { Console, native_console };\n\nfn text(flag: Bool) -> String {\n  return match flag {\n    true => \"true\",\n    false => \"false\",\n  };\n}\n\nfn number(option: Option<Int>) -> String {\n  return match option {\n    Option.Some { value } => \"some {value}\",\n    Option.None => \"none\",\n  };\n}\n\nfn nothing() -> Option<Int> {\n  return Option.None;\n}\n\n";

fn lines(name: &str, statements: &str) -> Vec<String> {
    let source = format!(
        "{HEAD}fn main() -> ExitCode {{\n  with native_console();\n  {statements}\n  return ExitCode.Success;\n}}\n"
    );
    let outcome = run(name, &source);
    assert_eq!(outcome.exit_code, 0, "{name}");
    outcome.lines
}

fn expect(name: &str, statements: &str, expected: &[&str]) {
    assert_eq!(lines(name, statements), expected, "{name}");
}

#[test]
fn any_stops_calling_its_function_once_the_result_is_known() {
    expect(
        "any",
        "let found = Array.any([1i, 2i, 3i, 4i], (n) => {\n    Console.print(\"visit {n}\");\n    return n == 2i;\n  },);\n  Console.print(text(found));",
        &["visit 1", "visit 2", "true"],
    );
    expect(
        "any_empty",
        "let found = Array.any(Array.empty<Int>(), (n) => {\n    Console.print(\"visit {n}\");\n    return true;\n  },);\n  Console.print(text(found));",
        &["false"],
    );
}

#[test]
fn all_stops_calling_its_function_once_the_result_is_known() {
    expect(
        "all",
        "let every = Array.all([1i, 2i, 3i, 4i], (n) => {\n    Console.print(\"visit {n}\");\n    return n < 3i;\n  },);\n  Console.print(text(every));",
        &["visit 1", "visit 2", "visit 3", "false"],
    );
    expect(
        "all_empty",
        "let every = Array.all(Array.empty<Int>(), (n) => n > 0i);\n  Console.print(text(every));",
        &["true"],
    );
}

#[test]
fn find_stops_calling_its_function_once_the_result_is_known() {
    expect(
        "find",
        "let found = Array.find([1i, 2i, 3i, 4i], (n) => {\n    Console.print(\"visit {n}\");\n    return n >= 2i;\n  },);\n  Console.print(number(found));",
        &["visit 1", "visit 2", "some 2"],
    );
    expect(
        "find_none",
        "let found = Array.find([1i, 2i], (n) => {\n    Console.print(\"visit {n}\");\n    return n > 5i;\n  },);\n  Console.print(number(found));",
        &["visit 1", "visit 2", "none"],
    );
}

#[test]
fn find_index_stops_calling_its_function_once_the_result_is_known() {
    expect(
        "find_index",
        "let found = Array.find_index([5i, 6i, 7i, 8i], (n) => {\n    Console.print(\"visit {n}\");\n    return n >= 7i;\n  },);\n  Console.print(number(found));",
        &["visit 5", "visit 6", "visit 7", "some 2"],
    );
}

#[test]
fn take_while_stops_calling_its_function_once_the_result_is_known() {
    expect(
        "take_while",
        "let kept = Array.take_while([1i, 2i, 3i, 1i], (n) => {\n    Console.print(\"visit {n}\");\n    return n < 3i;\n  },);\n  let kept_count = Array.length(kept);\n  Console.print(\"kept {kept_count}\");",
        &["visit 1", "visit 2", "visit 3", "kept 2"],
    );
}

#[test]
fn drop_while_stops_calling_its_function_once_the_result_is_known() {
    expect(
        "drop_while",
        "let kept = Array.drop_while([1i, 2i, 3i, 1i], (n) => {\n    Console.print(\"visit {n}\");\n    return n < 3i;\n  },);\n  let kept_count = Array.length(kept);\n  Console.print(\"kept {kept_count}\");",
        &["visit 1", "visit 2", "visit 3", "kept 2"],
    );
}

#[test]
fn the_other_visiting_functions_call_their_function_once_per_item_in_order() {
    expect(
        "map",
        "let out = Array.map([1i, 2i, 3i], (n) => {\n    Console.print(\"visit {n}\");\n    return n * 2i;\n  },);\n  let length_count = Array.length(out);\n  Console.print(\"length {length_count}\");",
        &["visit 1", "visit 2", "visit 3", "length 3"],
    );
    expect(
        "map_indexed",
        "let out = Array.map_indexed([7i, 8i], (n, i) => {\n    Console.print(\"visit {n} at {i}\");\n    return n;\n  },);\n  let length_count = Array.length(out);\n  Console.print(\"length {length_count}\");",
        &["visit 7 at 0", "visit 8 at 1", "length 2"],
    );
    expect(
        "filter",
        "let out = Array.filter([1i, 2i, 3i], (n) => {\n    Console.print(\"visit {n}\");\n    return n != 2i;\n  },);\n  let length_count = Array.length(out);\n  Console.print(\"length {length_count}\");",
        &["visit 1", "visit 2", "visit 3", "length 2"],
    );
    expect(
        "flat_map",
        "let out = Array.flat_map([1i, 2i], (n) => {\n    Console.print(\"visit {n}\");\n    return [n, n];\n  },);\n  let length_count = Array.length(out);\n  Console.print(\"length {length_count}\");",
        &["visit 1", "visit 2", "length 4"],
    );
    expect(
        "reduce",
        "let out = Array.reduce([1i, 2i, 3i], 0i, (total, n) => {\n    Console.print(\"visit {total} {n}\");\n    return total + n;\n  },);\n  Console.print(\"total {out}\");",
        &["visit 0 1", "visit 1 2", "visit 3 3", "total 6"],
    );
    expect(
        "each",
        "Array.each([1i, 2i, 3i], (n) => Console.print(\"visit {n}\"));",
        &["visit 1", "visit 2", "visit 3"],
    );
    expect(
        "partition",
        "let out = Array.partition([1i, 2i, 3i], (n) => {\n    Console.print(\"visit {n}\");\n    return n > 1i;\n  },);\n  let matching_count = Array.length(out.matching);\n  Console.print(\"matching {matching_count}\");",
        &["visit 1", "visit 2", "visit 3", "matching 2"],
    );
    expect(
        "zip_with",
        "let out = Array.zip_with([1i, 2i, 3i], [10i, 20i], (a, b) => {\n    Console.print(\"visit {a} {b}\");\n    return a + b;\n  },);\n  let length_count = Array.length(out);\n  Console.print(\"length {length_count}\");",
        &["visit 1 10", "visit 2 20", "length 2"],
    );
    expect(
        "map_filter",
        "let out = Map.filter(#{ 1i: 10i, 2i: 20i, 3i: 30i }, (k, v) => {\n    Console.print(\"visit {k} {v}\");\n    return k != 2i;\n  },);\n  let size_count = Map.size(out);\n  Console.print(\"size {size_count}\");",
        &["visit 1 10", "visit 2 20", "visit 3 30", "size 2"],
    );
}

#[test]
fn a_function_over_an_option_or_a_result_calls_its_function_once_or_not_at_all() {
    expect(
        "option_map",
        "let some = Option.map(Option.Some { value: 4i }, (n) => {\n    Console.print(\"visit {n}\");\n    return n;\n  },);\n  let none = Option.map(nothing(), (n) => {\n    Console.print(\"visit {n}\");\n    return n;\n  },);\n  Console.print(number(some));\n  Console.print(number(none));",
        &["visit 4", "some 4", "none"],
    );
}

#[test]
fn a_comparison_function_orders_the_result_whatever_the_number_of_calls() {
    expect(
        "sort",
        "let out = Array.sort([3i, 1i, 2i], (a, b) => Int.compare(a, b));\n  Console.print(number(Array.first(out)));\n  Console.print(number(Array.last(out)));",
        &["some 1", "some 3"],
    );
}

fn call_counts(group: &str, function: &str, test: &str) -> Vec<i64> {
    let mut calls = Vec::new();
    for size in [100i64, 400i64] {
        let callback = format!("(n) => {{\n    Console.print(\"v\");\n    return {test};\n  }}");
        let statements = match function {
            "each" => format!(
                "Array.each(Array.range(0i, {size}i), (n) => {{\n    Console.print(\"v\");\n    let _ = n;\n  }},);"
            ),
            name => format!("let _ = Array.{name}(Array.range(0i, {size}i), {callback},);"),
        };
        let printed = lines(&format!("{group}_{function}_{size}"), &statements);
        assert!(printed.iter().all(|line| line == "v" || line.is_empty()));
        calls.push(printed.len() as i64);
    }
    calls
}

#[test]
fn the_number_of_calls_grows_with_the_items_and_no_faster() {
    for (function, test) in [
        ("any", "n < 0i"),
        ("find", "n < 0i"),
        ("find_index", "n < 0i"),
        ("all", "n >= 0i"),
        ("take_while", "n >= 0i"),
        ("drop_while", "n >= 0i"),
        ("filter", "n < 50i"),
        ("map", "n < 50i"),
        ("each", "n < 50i"),
    ] {
        assert_eq!(
            call_counts("grows", function, test),
            [100, 400],
            "{function}"
        );
    }
}

#[test]
fn the_number_of_calls_of_a_stopping_function_does_not_grow_with_the_items_after_the_stop() {
    for (function, test, calls) in [
        ("any", "n < 50i", 1),
        ("find", "n < 50i", 1),
        ("find_index", "n < 50i", 1),
        ("all", "n < 50i", 51),
        ("take_while", "n < 50i", 51),
        ("drop_while", "n < 50i", 51),
    ] {
        assert_eq!(
            call_counts("stops", function, test),
            [calls, calls],
            "{function}"
        );
    }
}

#[test]
fn a_function_value_that_prints_runs_after_it_passes_through_a_generic_function() {
    let source = "from \"@tero/host\" import { Console, native_console };\n\nfn same<T>(value: T) -> T {\n  return value;\n}\n\nfn main() -> ExitCode {\n  with native_console();\n  let say = same(() => Console.print(\"hi\"));\n  say();\n  let other = Option.value_or(Option.None, () => Console.print(\"there\"));\n  other();\n  let outer = () => () => Console.print(\"again\");\n  let inner = outer();\n  inner();\n  return ExitCode.Success;\n}\n";
    let outcome = run("pass_through", source);
    assert_eq!(outcome.exit_code, 0);
    assert_eq!(outcome.lines, ["hi", "there", "again"]);
}
