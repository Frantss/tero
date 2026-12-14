mod support;

use support::*;

fn run_source(name: &str, main: &str) -> Run {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    run_everywhere(name, &compile_valid(&project))
}

const CONTENT: &str = r#"from "@tero/host" import { Console, native_console };

type Shelf = { name: String, rows: Map<String, Array<Int>>, tags: Set<String> };

fn same_arrays(first: Array<Int>, second: Array<Int>) -> Bool {
  return first == second;
}

fn same_maps(first: Map<String, Int>, second: Map<String, Int>) -> Bool {
  return first == second;
}

fn same_sets(first: Set<Int>, second: Set<Int>) -> Bool {
  return first == second;
}

fn same_shelves(first: Shelf, second: Shelf) -> Bool {
  return first == second;
}

fn different_shelves(first: Shelf, second: Shelf) -> Bool {
  return first != second;
}

fn deep(first: Array<Map<String, Set<Array<Int>>>>, second: Array<Map<String, Set<Array<Int>>>>) -> Bool {
  return first == second;
}

fn main() -> ExitCode {
  with native_console();
  let arrays = same_arrays([1i, 2i], [1i, 2i]);
  let reordered = same_arrays([1i, 2i], [2i, 1i]);
  let shorter = same_arrays([1i, 2i], [1i]);
  let empty = same_arrays([], []);
  Console.print("{arrays} {reordered} {shorter} {empty}");
  let ab = Map.insert(Map.insert(Map.empty<String, Int>(), "a", 1i), "b", 2i);
  let ba = Map.insert(Map.insert(Map.empty<String, Int>(), "b", 2i), "a", 1i);
  let other = Map.insert(Map.insert(Map.empty<String, Int>(), "b", 3i), "a", 1i);
  let extra = Map.insert(ba, "c", 3i);
  let maps = same_maps(ab, ba);
  let changed = same_maps(ab, other);
  let larger = same_maps(ab, extra);
  Console.print("{maps} {changed} {larger}");
  let up = Set.insert(Set.insert(Set.insert(Set.empty<Int>(), 1i), 2i), 3i);
  let down = Set.insert(Set.insert(Set.insert(Set.empty<Int>(), 3i), 2i), 1i);
  let sets = same_sets(up, down);
  let fewer = same_sets(up, Set.remove(down, 2i));
  Console.print("{sets} {fewer}");
  let left = Shelf { name: "x", rows: Map.insert(Map.insert(Map.empty<String, Array<Int>>(), "p", [1i]), "q", [2i, 3i]), tags: Set.insert(Set.insert(Set.empty<String>(), "red"), "blue") };
  let right = Shelf { name: "x", rows: Map.insert(Map.insert(Map.empty<String, Array<Int>>(), "q", [2i, 3i]), "p", [1i]), tags: Set.insert(Set.insert(Set.empty<String>(), "blue"), "red") };
  let unlike = Shelf { name: "x", rows: Map.insert(Map.insert(Map.empty<String, Array<Int>>(), "q", [3i, 2i]), "p", [1i]), tags: Set.insert(Set.insert(Set.empty<String>(), "blue"), "red") };
  let same_shelf = same_shelves(left, right);
  let other_shelf = different_shelves(left, unlike);
  Console.print("{same_shelf} {other_shelf}");
  let first = [Map.insert(Map.empty<String, Set<Array<Int>>>(), "k", Set.insert(Set.insert(Set.empty<Array<Int>>(), [1i]), [2i, 3i]))];
  let second = [Map.insert(Map.empty<String, Set<Array<Int>>>(), "k", Set.insert(Set.insert(Set.empty<Array<Int>>(), [2i, 3i]), [1i]))];
  let third = [Map.insert(Map.empty<String, Set<Array<Int>>>(), "k", Set.insert(Set.insert(Set.empty<Array<Int>>(), [3i, 2i]), [1i]))];
  let nested = deep(first, second);
  let unequal = deep(first, third);
  Console.print("{nested} {unequal}");
  return ExitCode.Success;
}
"#;

#[test]
fn arrays_compare_in_order_and_maps_and_sets_by_content_at_every_depth() {
    let run = run_source("collections-content", CONTENT);
    assert_eq!(
        run.stdout,
        "true false false true\ntrue false false\ntrue false\ntrue true\ntrue false\n"
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

const NAN: &str = r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let nan = Float.sqrt(Option.value_or(Float.parse("-1.0"), 0.0f));
  let zero = 0.0f;
  let negative = -0.0f;
  let first = [nan];
  let second = [nan];
  let same = first == second;
  let signed = [zero] == [negative];
  Console.print("{same} {signed}");
  return ExitCode.Success;
}
"#;

#[test]
fn collection_items_follow_the_float_rules_of_equality() {
    let run = run_source("collections-nan", NAN);
    assert_eq!(run.stdout, "false true\n");
    assert_eq!(run.end, exit_line(0));
}

const KEYS: &str = r#"from "@tero/host" import { Console, native_console };

fn name_of(table: Map<Set<Int>, String>, key: Set<Int>) -> String {
  return match Map.get(table, key) {
    Option.Some { value } => value,
    Option.None => "none",
  };
}

fn size_of(table: Map<Map<String, Int>, String>, key: Map<String, Int>) -> String {
  return match Map.get(table, key) {
    Option.Some { value } => value,
    Option.None => "none",
  };
}

fn main() -> ExitCode {
  with native_console();
  let up = Set.insert(Set.insert(Set.insert(Set.empty<Int>(), 1i), 2i), 3i);
  let down = Set.insert(Set.insert(Set.insert(Set.empty<Int>(), 3i), 2i), 1i);
  let table = Map.insert(Map.empty<Set<Int>, String>(), up, "set");
  let found = name_of(table, down);
  let missing = name_of(table, Set.remove(down, 1i));
  Console.print("{found} {missing}");
  let ab = Map.insert(Map.insert(Map.empty<String, Int>(), "a", 1i), "b", 2i);
  let ba = Map.insert(Map.insert(Map.empty<String, Int>(), "b", 2i), "a", 1i);
  let rows = Map.insert(Map.empty<Map<String, Int>, String>(), ab, "map");
  let same = size_of(rows, ba);
  Console.print(same);
  let members = Set.insert(Set.insert(Set.empty<Set<Int>>(), up), down);
  let size = Set.size(members);
  let lists = Set.insert(Set.insert(Set.insert(Set.empty<Array<Int>>(), [1i, 2i]), [2i, 1i]), [1i, 2i]);
  let list_size = Set.size(lists);
  Console.print("{size} {list_size}");
  return ExitCode.Success;
}
"#;

#[test]
fn equal_collections_hash_equal_so_they_find_each_other_as_keys_and_items() {
    let run = run_source("collections-keys", KEYS);
    assert_eq!(run.stdout, "set none\nmap\n1 2\n");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

fn scaled(count: usize, compare: bool) -> String {
    let literal = match count {
        1_000 => "1_000",
        100_000 => "100_000",
        _ => unreachable!(),
    };
    let (sets, maps, lists) = if compare {
        ("left == right", "table == mirror", "first == second")
    } else {
        (
            "Set.size(left) == Set.size(right)",
            "Map.size(table) == Map.size(mirror)",
            "Array.length(first) == Array.length(second)",
        )
    };
    format!(
        r#"from "@tero/host" import {{ Console, native_console }};

fn up_map(table: Map<Int, Int>, index: Int, count: Int) -> Map<Int, Int> {{
  return match index == count {{
    true => table,
    false => up_map(Map.insert(table, index, index + 1i), index + 1i, count),
  }};
}}

fn down_map(table: Map<Int, Int>, index: Int) -> Map<Int, Int> {{
  return match index == 0i {{
    true => table,
    false => down_map(Map.insert(table, index - 1i, index), index - 1i),
  }};
}}

fn up_set(items: Set<Int>, index: Int, count: Int) -> Set<Int> {{
  return match index == count {{
    true => items,
    false => up_set(Set.insert(items, index), index + 1i, count),
  }};
}}

fn down_set(items: Set<Int>, index: Int) -> Set<Int> {{
  return match index == 0i {{
    true => items,
    false => down_set(Set.insert(items, index - 1i), index - 1i),
  }};
}}

fn main() -> ExitCode {{
  with native_console();
  let count = {literal}i;
  let left = up_set(Set.empty<Int>(), 0i, count);
  let right = down_set(Set.empty<Int>(), count);
  let table = up_map(Map.empty<Int, Int>(), 0i, count);
  let mirror = down_map(Map.empty<Int, Int>(), count);
  let first = Array.repeat([1i, 2i], count);
  let second = Array.repeat([1i, 2i], count);
  let sets = {sets};
  let maps = {maps};
  let lists = {lists};
  Console.print("{{sets}} {{maps}} {{lists}}");
  return ExitCode.Success;
}}
"#
    )
}

fn counts_of(count: usize, compare: bool) -> Vec<u64> {
    let mut project = program("hello");
    project.insert("app/main.tero", &scaled(count, compare));
    let bytes = compile_valid(&project);
    let name = format!("collections-scale-{count}-{compare}");
    let run = run_everywhere(&name, &bytes);
    assert_eq!(run.stdout, "true true true\n", "{count}");
    count_calls(&name, &bytes, &["rt_map_find", "rt_walk_push"])
}

#[test]
fn comparing_collections_costs_one_lookup_per_item_and_a_constant_number_of_walk_jobs() {
    let work = |count: usize| {
        let with = counts_of(count, true);
        let without = counts_of(count, false);
        (with[0] - without[0], with[1] - without[1])
    };
    let (small_lookups, small_jobs) = work(1_000);
    let (large_lookups, large_jobs) = work(100_000);
    assert_eq!(small_lookups, 2_000, "[expressions.comparison.collections]");
    assert_eq!(
        large_lookups, 200_000,
        "[expressions.comparison.collections]"
    );
    assert_eq!(
        small_jobs, large_jobs,
        "[expressions.comparison.collections]"
    );
    assert!(large_jobs <= 4, "{large_jobs}");
}
