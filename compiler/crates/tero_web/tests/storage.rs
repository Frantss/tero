mod support;

use support::*;
use tero_base::VirtualProject;

fn with_main(main: &str) -> VirtualProject {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    project
}

fn printed(name: &str, body: &str) -> String {
    printed_with(name, "", body)
}

fn printed_with(name: &str, items: &str, body: &str) -> String {
    let main = format!(
        "from \"@tero/host\" import {{ Console, native_console }};\n\n{items}\nfn main() -> ExitCode {{\n  with native_console();\n{body}\n  return ExitCode.Success;\n}}\n"
    );
    let bytes = compile_valid(&with_main(&main));
    let run = run_everywhere(name, &bytes);
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
    run.stdout
}

#[test]
fn arrays_grow_by_append_prepend_and_concat_without_changing_the_values_they_grew_from() {
    let out = printed(
        "arrays",
        r#"  let words = ["b", "a", "c"];
  let appended = [...words, "d"];
  let prepended = ["z", ...words];
  let joined = Array.concat(words, appended);
  let other = [...words, "e"];
  let size = Array.length(joined);
  Console.print(String.join(words, ","));
  Console.print(String.join(appended, ","));
  Console.print(String.join(prepended, ","));
  Console.print(String.join(joined, ","));
  Console.print(String.join(other, ","));
  Console.print("{size}");"#,
    );
    assert_eq!(out, "b,a,c\nb,a,c,d\nz,b,a,c\nb,a,c,b,a,c,d\nb,a,c,e\n7\n");
}

#[test]
fn an_array_literal_with_one_spread_copies_the_spread_between_its_items() {
    let out = printed(
        "spread-literal",
        r#"  let words = ["b", "c"];
  let around = ["a", ...words, "d", "e"];
  let size = Array.length(around);
  Console.print(String.join(around, ""));
  Console.print("{size}");"#,
    );
    assert_eq!(out, "abcde\n5\n");
}

#[test]
fn array_functions_without_a_body_run_in_the_runtime() {
    let out = printed(
        "array-functions",
        r#"  let words = ["a", "b", "c", "d"];
  let reversed = Array.reverse(words);
  let middle = Array.slice(words, 1i, 3i);
  let clamped = Array.slice(words, -5i, 99i);
  let repeated = Array.repeat("ab", 3i);
  let none = Array.repeat("ab", 0i);
  let range = Array.range(3i, 8i);
  let empty = Array.empty<String>();
  let count = Array.length(range);
  let kept = Array.length(none);
  Console.print(String.join(reversed, ""));
  Console.print(String.join(middle, ""));
  Console.print(String.join(clamped, ""));
  Console.print(String.join(repeated, "-"));
  Console.print(String.join(empty, "-"));
  Console.print("{count} {kept}");"#,
    );
    assert_eq!(out, "dcba\nbc\nabcd\nab-ab-ab\n\n5 0\n");
}

#[test]
fn strings_are_read_and_cut_by_code_point() {
    let out = printed(
        "strings",
        r#"  let text = "  año nuevo,  Ñandú  ";
  let trimmed = String.trim(text);
  let length = String.length(trimmed);
  let upper = String.to_upper(trimmed);
  let lower = String.to_lower(upper);
  let sliced = String.slice(trimmed, 1i, 6i);
  let points = String.join(String.code_points("año"), "|");
  let parts = String.join(String.split("a,,b", ","), ";");
  let replaced = String.replace("aaaa", "aa", "b");
  let repeated = String.repeat("ab", 3i);
  let start = String.trim_start("  x ");
  let end = String.trim_end(" x  ");
  Console.print("{length}");
  Console.print(upper);
  Console.print(lower);
  Console.print(sliced);
  Console.print(points);
  Console.print(parts);
  Console.print(replaced);
  Console.print(repeated);
  Console.print("[{start}][{end}]");"#,
    );
    assert_eq!(
        out,
        "17\nAÑO NUEVO,  ÑANDÚ\naño nuevo,  ñandú\nño nu\na|ñ|o\na;;b\nbb\nababab\n[x ][ x]\n"
    );
}

#[test]
fn sets_keep_insertion_order_and_drop_repeats() {
    let out = printed(
        "sets",
        r#"  let names = #["ada", "grace", "alan"];
  let more = Set.insert(Set.insert(names, "grace"), "edsger");
  let again = Set.insert(more, "ada");
  let fewer = Set.remove(again, "grace");
  let size = Set.size(names);
  let more_size = Set.size(again);
  Console.print(String.join(Set.to_array(names), ","));
  Console.print(String.join(Set.to_array(again), ","));
  Console.print(String.join(Set.to_array(fewer), ","));
  Console.print("{size} {more_size}");"#,
    );
    assert_eq!(
        out,
        "ada,grace,alan\nada,grace,alan,edsger\nada,alan,edsger\n3 4\n"
    );
}

#[test]
fn maps_count_their_entries_and_forget_removed_keys() {
    let out = printed(
        "maps",
        r#"  let ages = #{ "ada": 36i, "grace": 45i, "alan": 41i };
  let more = Map.insert(ages, "edsger", 72i);
  let replaced = Map.insert(more, "ada", 37i);
  let fewer = Map.remove(replaced, "grace");
  let absent = Map.remove(fewer, "nobody");
  let before = Map.size(ages);
  let after = Map.size(replaced);
  let removed = Map.size(fewer);
  let same = Map.size(absent);
  Console.print("{before} {after} {removed} {same}");"#,
    );
    assert_eq!(out, "3 4 3 3\n");
}

fn ended(name: &str, body: &str) -> (String, String) {
    let main = format!(
        "from \"@tero/host\" import {{ Console, native_console }};\n\nfn main() -> ExitCode {{\n  with native_console();\n{body}\n  return ExitCode.Success;\n}}\n"
    );
    let bytes = compile_valid(&with_main(&main));
    let run = run_everywhere(name, &bytes);
    (run.stdout, run.end)
}

fn memory_defect(line: u32, column: u32) -> String {
    format!(
        r#"{{"event":"defect","end":{{"kind":"defect","defect":{{"rule":"memory.defect.memory","site":{{"path":"app/main.tero","line":{line},"column":{column}}}}}}}}}"#
    )
}

#[test]
fn a_range_that_cannot_fit_in_memory_is_the_memory_defect_at_the_call() {
    let (stdout, end) = ended(
        "range-defect",
        r#"  Console.print("before");
  let big = Array.range(0i, 5_000_000_000i);
  let count = Array.length(big);
  Console.print("{count}");"#,
    );
    assert_eq!(stdout, "before\n");
    assert_eq!(end, memory_defect(6, 13));
}

#[test]
fn a_repeat_count_beyond_the_largest_array_is_the_memory_defect_at_the_call() {
    let (stdout, end) = ended(
        "repeat-defect",
        r#"  let big = Array.repeat("x", 3_000_000_000i);
  let count = Array.length(big);
  Console.print("{count}");"#,
    );
    assert_eq!(stdout, "");
    assert_eq!(end, memory_defect(5, 13));
}

#[test]
fn a_text_longer_than_the_largest_string_is_the_memory_defect_at_the_call() {
    let (stdout, end) = ended(
        "text-defect",
        r#"  let big = String.repeat("abcdefgh", 400_000_000i);
  Console.print(big);"#,
    );
    assert_eq!(stdout, "");
    assert_eq!(end, memory_defect(5, 13));
}

fn generated_inserts(prefix: &str, count: u32, key: impl Fn(u32) -> String) -> String {
    let mut body = String::new();
    let mut previous = prefix.to_string();
    for index in 0..count {
        let current = format!("step_{index}");
        body.push_str(&format!(
            "  let {current} = Set.insert({previous}, {});\n",
            key(index)
        ));
        previous = current;
    }
    body.push_str(&format!(
        "  let size = Set.size({previous});\n  Console.print(\"{{size}}\");\n"
    ));
    body
}

#[test]
fn int_keys_find_their_repeats_through_the_hashed_index() {
    let mut body = String::from("  let start = Set.empty<Int>();\n");
    body.push_str(&generated_inserts("start", 120, |index| {
        format!("{}i", (index * 7) % 50)
    }));
    assert_eq!(printed("int-set", &body), "50\n");
}

#[test]
fn string_keys_find_their_repeats_through_the_hashed_index() {
    let mut body = String::from("  let start = Set.empty<String>();\n");
    body.push_str(&generated_inserts("start", 90, |index| {
        format!("\"key {}\"", (index * 11) % 30)
    }));
    assert_eq!(printed("string-set", &body), "30\n");
}

#[test]
fn float_keys_are_equal_by_value_so_zero_and_negative_zero_are_one_key() {
    let mut body = String::from("  let start = Set.empty<Float>();\n");
    body.push_str(&generated_inserts("start", 40, |index| match index {
        0 => "0.0f".to_string(),
        1 => "-0.0f".to_string(),
        _ => format!("{}.5f", index % 12),
    }));
    assert_eq!(printed("float-set", &body), "13\n");
}

#[test]
fn a_map_with_many_keys_forgets_exactly_the_removed_ones() {
    let mut body = String::from("  let start = Map.empty<String, Int>();\n");
    let mut previous = "start".to_string();
    for index in 0..40 {
        let current = format!("step_{index}");
        body.push_str(&format!(
            "  let {current} = Map.insert({previous}, \"key {index}\", {index}i);\n"
        ));
        previous = current;
    }
    for index in (0..40).step_by(4) {
        let current = format!("cut_{index}");
        body.push_str(&format!(
            "  let {current} = Map.remove({previous}, \"key {index}\");\n"
        ));
        previous = current;
    }
    body.push_str(&format!(
        "  let size = Map.size({previous});\n  Console.print(\"{{size}}\");\n"
    ));
    assert_eq!(printed("map-removals", &body), "30\n");
}

#[test]
fn options_from_array_get_map_get_and_templates_carry_the_item_or_nothing() {
    let out = printed(
        "options",
        r#"  let words = ["a", "b", "c"];
  let present = match Array.get(words, 1i) {
    Option.Some { value } => value,
    Option.None => "none",
  };
  let past = match Array.get(words, 3i) {
    Option.Some { value } => value,
    Option.None => "none",
  };
  let negative = match Array.get(words, -1i) {
    Option.Some { value } => value,
    Option.None => "none",
  };
  let ages = Map.insert(Map.insert(Map.empty<String, Int>(), "ada", 36i), "grace", 45i);
  let found = match Map.get(ages, "grace") {
    Option.Some { value } => value,
    Option.None => 0i,
  };
  let missing = match Map.get(ages, "alan") {
    Option.Some { value } => value,
    Option.None => 0i,
  };
  Console.print(present);
  Console.print(past);
  Console.print(negative);
  Console.print("{found} {missing}");"#,
    );
    assert_eq!(out, "b\nnone\nnone\n45 0\n");
}

#[test]
fn string_templates_bind_their_placeholders_to_the_shortest_text() {
    let out = printed(
        "templates",
        r#"  let id = "inv_12-7-9";
  let label = match id {
    "inv_{number}-{rest}" => "{number} then {rest}",
    _ => "no match",
  };
  let other = match "bill_1" {
    "inv_{number}-{rest}" => "{number} then {rest}",
    _ => "no match",
  };
  Console.print(label);
  Console.print(other);"#,
    );
    assert_eq!(out, "12 then 7-9\nno match\n");
}

#[test]
fn records_and_arrays_are_keys_by_structure() {
    let out = printed_with(
        "structural-keys",
        "type Point = {\n  x: Int,\n  y: Int,\n};\n",
        r#"  let origin = Point { x: 0i, y: 0i };
  let seen = Set.insert(Set.insert(Set.insert(Set.empty<Point>(), origin), Point { x: 3i, y: 4i }), Point { x: 0i, y: 0i });
  let size = Set.size(seen);
  let names = Map.insert(Map.empty<Point, String>(), Point { x: 3i, y: 4i }, "far");
  let named = match Map.get(names, Point { x: 3i, y: 4i }) {
    Option.Some { value } => value,
    Option.None => "unknown",
  };
  let lost = match Map.get(names, Point { x: 4i, y: 3i }) {
    Option.Some { value } => value,
    Option.None => "unknown",
  };
  Console.print("{size}");
  Console.print(named);
  Console.print(lost);"#,
    );
    assert_eq!(out, "2\nfar\nunknown\n");
}

#[test]
fn an_array_as_a_key_stops_at_the_open_rule_for_comparing_collections() {
    let main = "from \"@tero/host\" import { Console, native_console };\n\nfn main() -> ExitCode {\n  with native_console();\n  let lists = Set.insert(Set.insert(Set.empty<Array<String>>(), [\"a\"]), [\"a\"]);\n  let count = Set.size(lists);\n  Console.print(\"{count}\");\n  return ExitCode.Success;\n}\n";
    let run = run_everywhere("array-keys", &compile_valid(&with_main(main)));
    assert_eq!(run.stdout, "");
    assert_eq!(
        run.end,
        r#"{"event":"undecided","end":{"kind":"undecided","undecided":{"rule":"expressions.comparison.collections","site":null}}}"#
    );
}

#[test]
fn map_entries_and_set_items_come_back_in_insertion_order() {
    let out = printed(
        "ordered-reads",
        r#"  let ages = Map.insert(Map.insert(Map.insert(Map.empty<String, Int>(), "ada", 36i), "grace", 45i), "ada", 37i);
  let entries = Map.entries(ages);
  let second = match Array.get(entries, 1i) {
    Option.Some { value } => "{value.key}={value.value}",
    Option.None => "none",
  };
  let first = match Array.get(entries, 0i) {
    Option.Some { value } => "{value.key}={value.value}",
    Option.None => "none",
  };
  let items = Set.to_array(Set.insert(Set.insert(Set.insert(Set.empty<Int>(), 30i), 10i), 20i));
  let middle = match Array.get(items, 1i) {
    Option.Some { value } => value,
    Option.None => 0i,
  };
  let count = Array.length(entries);
  Console.print(first);
  Console.print(second);
  Console.print("{middle} {count}");"#,
    );
    assert_eq!(out, "ada=37\ngrace=45\n10 2\n");
}

#[test]
fn a_chain_of_arrays_that_die_as_they_grow_keeps_every_item() {
    let out = printed(
        "dead-chain",
        r#"  let first = ["a", "b"];
  let second = [...first, "c"];
  let third = [...second, "d"];
  let fourth = [...third, "e"];
  let size = Array.length(fourth);
  Console.print(String.join(fourth, ","));
  Console.print("{size}");"#,
    );
    assert_eq!(out, "a,b,c,d,e\n5\n");
}

#[test]
fn a_borrowed_array_passed_on_with_one_more_item_is_a_new_value() {
    let out = printed_with(
        "borrowed-grow",
        "fn start(items: Array<String>) -> Array<String> {\n  return [...items, \"z\"];\n}\n",
        r#"  let base = Array.append(Array.empty<String>(), "a");
  let first = start(base);
  let second = start(base);
  let third = start(first);
  Console.print(String.join(base, ","));
  Console.print(String.join(first, ","));
  Console.print(String.join(second, ","));
  Console.print(String.join(third, ","));"#,
    );
    assert_eq!(out, "a\na,z\na,z\na,z,z\n");
}

#[test]
fn sets_and_maps_that_are_inserted_into_without_consuming_keep_their_own_contents() {
    let out = printed_with(
        "borrowed-insert",
        "fn widen(items: Set<String>) -> Set<String> {\n  return Set.insert(items, \"b\");\n}\n\nfn same(items: Set<String>) -> Set<String> {\n  return Set.insert(items, \"a\");\n}\n\nfn price(prices: Map<String, Int>) -> Map<String, Int> {\n  return Map.insert(prices, \"x\", 9i);\n}\n",
        r#"  let base = Set.insert(Set.empty<String>(), "a");
  let wider = widen(base);
  let again = same(base);
  let prices = Map.insert(Map.empty<String, Int>(), "x", 1i);
  let changed = price(prices);
  let before = match Map.get(prices, "x") {
    Option.Some { value } => value,
    Option.None => 0i,
  };
  let after = match Map.get(changed, "x") {
    Option.Some { value } => value,
    Option.None => 0i,
  };
  Console.print(String.join(Set.to_array(base), ","));
  Console.print(String.join(Set.to_array(wider), ","));
  Console.print(String.join(Set.to_array(again), ","));
  Console.print("{before} {after}");"#,
    );
    assert_eq!(out, "a\na,b\na\n1 9\n");
}
