#[path = "support/frame.rs"]
mod frame;
mod support;

use frame::lower;
use support::*;

const SOURCE: &str = r#"from "@tero/host" import { Console, native_console };

let seed = [1i, 2i, 3i];
let table = #{ 1i: 10i, 2i: 20i };
let words = ["a", "b"];

fn probe_storage_address(value: Array<Int>) -> Int {
  return Array.length(value);
}

fn probe_storage_address_table(value: Map<Int, Int>) -> Int {
  return Map.size(value);
}

fn grow(acc: Array<Int>, count: Int) -> Array<Int> {
  return match count {
    0i => acc,
    _ => grow(Array.append(acc, count), count - 1i),
  };
}

fn overwrite(acc: Map<Int, Int>, count: Int) -> Map<Int, Int> {
  return match count {
    0i => acc,
    _ => overwrite(Map.insert(acc, 1i, count), count - 1i),
  };
}

fn extend(acc: Array<String>, count: Int) -> Array<String> {
  return match count {
    0i => acc,
    _ => extend(Array.append(acc, "x"), count - 1i),
  };
}

fn total(items: Array<Int>) -> Int {
  return Array.reduce(items, 0i, (sum, item) => sum + item);
}

fn value_of(rows: Map<Int, Int>, key: Int) -> Int {
  return match Map.get(rows, key) {
    Option.Some { value } => value,
    Option.None => -1i,
  };
}

fn main() -> ExitCode {
  with native_console();
  let before = probe_storage_address(seed);
  let grown = grow(seed, 50i);
  let after = probe_storage_address(seed);
  let elsewhere = probe_storage_address(grown);
  let same_address = before == after;
  let new_address = before != elsewhere;
  Console.print("{same_address} {new_address}");
  let kept = total(seed);
  let count = Array.length(grown);
  let sum = total(grown);
  Console.print("{kept} {count} {sum}");
  let overwritten = overwrite(table, 30i);
  let first = value_of(table, 1i);
  let second = value_of(table, 2i);
  let changed = value_of(overwritten, 1i);
  let size = Map.size(table);
  Console.print("{first} {second} {changed} {size}");
  let table_before = probe_storage_address_table(table);
  let overwritten_again = overwrite(table, 3i);
  let table_after = probe_storage_address_table(table);
  let table_elsewhere = probe_storage_address_table(overwritten_again);
  let table_stays = table_before == table_after;
  let table_copied = table_before != table_elsewhere;
  Console.print("{table_stays} {table_copied}");
  let longer = extend(words, 20i);
  let short = Array.length(words);
  let long = Array.length(longer);
  Console.print("{short} {long}");
  return ExitCode.Success;
}
"#;

#[test]
fn a_loop_that_grows_a_value_that_started_as_a_constant_leaves_the_constant_where_it_was() {
    let (program, sources) = lower(SOURCE);
    let bytes = tero_wasm::emit(&program, &sources).expect("the program emits");
    let (written, rest) = printed(&run_everywhere("constants-in-place", &bytes, &Host::Web));
    assert_eq!(
        written,
        "true true\n6 53 1281\n10 20 1 2\ntrue true\n2 22\n"
    );
    assert_eq!(rest, [exit_line(0)]);
}

const SPINE: &str = r#"from "@tero/host" import { Console, native_console };

type L = | Nil | Cons { head: Int, tail: L };

let base = L.Cons { head: 100i, tail: L.Cons { head: 200i, tail: L.Nil } };

fn probe_storage_address_list(value: L) -> Int {
  return sum(value, 0i);
}

fn build(n: Int, acc: L) -> L {
  return match n {
    0i => acc,
    _ => build(n - 1i, L.Cons { head: n, tail: acc }),
  };
}

fn len(list: L, count: Int) -> Int {
  return match list {
    L.Nil => count,
    L.Cons { head: _, tail } => len(tail, count + 1i),
  };
}

fn sum(list: L, total: Int) -> Int {
  return match list {
    L.Nil => total,
    L.Cons { head, tail } => sum(tail, total + head),
  };
}

fn main() -> ExitCode {
  with native_console();
  let before = probe_storage_address_list(base);
  let built = build(3_000i, base);
  let after = probe_storage_address_list(base);
  let total = len(built, 0i);
  let kept = sum(base, 0i);
  let grown = sum(built, 0i);
  Console.print("{total} {kept} {grown}");
  let again = build(5i, base);
  let more = len(again, 0i);
  let sum_again = sum(base, 0i);
  Console.print("{more} {sum_again}");
  let same = before == after;
  Console.print("{same}");
  return ExitCode.Success;
}
"#;

#[test]
fn a_constant_list_that_is_the_tail_of_a_list_built_in_a_tail_loop_is_left_unchanged() {
    let (program, sources) = lower(SPINE);
    let bytes = tero_wasm::emit(&program, &sources).expect("the program emits");
    let (written, rest) = printed(&run_everywhere("constants-spine", &bytes, &Host::Web));
    assert_eq!(written, "3002 300 4501800\n7 300\ntrue\n");
    assert_eq!(rest, [exit_line(0)]);
}

#[test]
fn a_hundred_thousand_nested_nodes_emit_without_a_depth_limit() {
    use tero_base::Value;
    let (mut program, sources) = lower(SPINE);
    let base = program
        .constants
        .iter_mut()
        .find(|c| c.name.ends_with("base"))
        .unwrap();
    base.value = (0..100_000).fold(
        Value::Variant {
            index: 0,
            fields: vec![].into(),
        },
        |tail, i| Value::Variant {
            index: 1,
            fields: vec![Value::Int(i), tail].into(),
        },
    );
    let bytes = tero_wasm::emit(&program, &sources).expect("[bindings.constant.form]");
    assert!(bytes.len() < 3_000_000, "[bindings.constant.form]");
}

#[test]
fn named_spine_exceeds_the_old_bound() {
    let mut list = String::from("let node0 = L.Nil;\n");
    for i in 1..=66 {
        let prev = i - 1;
        list.push_str(&format!(
            "let node{i} = L.Cons {{head: {i}i, tail: node{prev}}};\n"
        ));
    }
    let source = SPINE.replace(
        "let base = L.Cons { head: 100i, tail: L.Cons { head: 200i, tail: L.Nil } };",
        &format!("{list}let base = node66;"),
    );
    let (program, sources) = lower(&source);
    let bytes = tero_wasm::emit(&program, &sources).unwrap();
    assert_eq!(
        frame::Node::new().run(&bytes),
        "3066 2211 4503711|71 2211|true",
        "[bindings.constant.form]"
    );
}

fn doubling(n: usize, seed: &str) -> String {
    let mut source = format!("from \"@tero/host\" import {{ Console, native_console }};\n{seed}\n");
    for i in 1..=n {
        let prev = i - 1;
        source.push_str(&format!("let r{i} = [r{prev}, r{prev}];\n"));
    }
    source
}

#[test]
fn a_doubling_array_emits_two_slots_and_two_relocations_per_step() {
    let mut sizes = vec![];
    let mut node = frame::Node::new();
    for n in [35, 70] {
        let mut source = doubling(n, "let r0 = [1i];");
        source.push_str(&format!("fn main() -> ExitCode {{with native_console(); let n=Array.length(r{n}); Console.print(\"{{n}}\"); return ExitCode.Success;}}"));
        let (program, sources) = lower(&source);
        tero_wasm::take_constant_steps();
        let bytes = tero_wasm::emit(&program, &sources).unwrap();
        assert_eq!(
            tero_wasm::take_constant_steps(),
            2 * (3 * n + 3),
            "[bindings.constant.compile_time]"
        );
        assert_eq!(node.run(&bytes), "2", "[bindings.constant.form]");
        let size: usize = wasmparser::Parser::new(0)
            .parse_all(&bytes)
            .filter_map(|p| match p.unwrap() {
                wasmparser::Payload::DataSection(s) => {
                    Some(s.into_iter().map(|d| d.unwrap().data.len()).sum::<usize>())
                }
                _ => None,
            })
            .sum();
        sizes.push(size);
    }
    assert_eq!(
        sizes[1] - sizes[0],
        35 * (8 + 2 * 8 + 2 * 4),
        "[bindings.constant.form]"
    );
}

#[test]
fn one_shared_map_is_relocated_and_indexed_once() {
    let mut source = doubling(
        70,
        "let r0 = #{1i: 10i, 2i: 20i, 3i: 30i, 4i: 40i, 5i: 50i, 6i: 60i, 7i: 70i, 8i: 80i, 9i: 90i};",
    );
    source.push_str(
        r#"
fn main() -> ExitCode {
    with native_console();
    let n = Array.length(r70);
    let row = Option.value_or(Array.get(r1, 1i), r0);
    let changed = Map.insert(row, 9i, 7i);
    let before = Option.value_or(Map.get(r0,9i),0i);
    let after = Option.value_or(Map.get(changed,9i),0i);
    Console.print("{n} {before} {after}");
    return ExitCode.Success;
}
"#,
    );
    let (program, sources) = lower(&source);
    let bytes = tero_wasm::emit(&program, &sources).unwrap();
    assert_eq!(
        frame::Node::new().run(&bytes),
        "2 90 7",
        "[memory.value.semantics]"
    );
    let mut rehash = None;
    let mut calls = 0;
    for payload in wasmparser::Parser::new(0).parse_all(&bytes) {
        match payload.unwrap() {
            wasmparser::Payload::ImportSection(imports) => {
                rehash = imports
                    .into_imports()
                    .map(Result::unwrap)
                    .filter(|i| matches!(i.ty, wasmparser::TypeRef::Func(_)))
                    .position(|i| i.name == "rt_map_rehash");
            }
            wasmparser::Payload::CodeSectionEntry(body) => {
                for op in body.get_operators_reader().unwrap() {
                    if matches!(op.unwrap(),wasmparser::Operator::Call{function_index} if Some(function_index as usize)==rehash)
                    {
                        calls += 1;
                    }
                }
            }
            _ => {}
        }
    }
    assert_eq!(calls, 1, "[bindings.constant.compile_time]");
}

#[test]
fn a_doubling_constant_compared_with_itself_prints_true() {
    let mut source = doubling(70, "let r0 = [1i];");
    source.push_str(
        r#"
fn main() -> ExitCode {
    with native_console();
    let same = r70 == r70;
    Console.print("{same}");
    return ExitCode.Success;
}
"#,
    );
    let (program, sources) = lower(&source);
    let bytes = tero_wasm::emit(&program, &sources).unwrap();
    assert_eq!(
        frame::Node::new().run(&bytes),
        "true",
        "[bindings.constant.form]"
    );
}

#[test]
fn rehash_and_lookup_handle_shared_key_subtrees() {
    let mut source = String::from(
        r#"from "@tero/host" import { Console, native_console };
type Tree = | Leaf { n: Int } | Pair { left: Tree, right: Tree };
"#,
    );
    for prefix in ["a", "b"] {
        source.push_str(&format!("let {prefix}0 = Tree.Leaf {{ n: 1i }};\n"));
        for i in 1..=70 {
            let prev = i - 1;
            source.push_str(&format!(
                "let {prefix}{i} = Tree.Pair {{ left: {prefix}{prev}, right: {prefix}{prev} }};\n"
            ));
        }
    }
    source.push_str(
        r#"
let table = #{a1: 1i,a2: 2i,a3: 3i,a4: 4i,a5: 5i,a6: 6i,a7: 7i,a8: 8i,a70: 70i};
fn leaf(n: Int) -> Tree { return Tree.Leaf { n }; }
fn main() -> ExitCode {
    with native_console();
    let dynamic = Tree.Pair { left: leaf(1i), right: leaf(1i) };
    let small = Option.value_or(Map.get(table,dynamic),0i);
    let mixed = Tree.Pair { left: a69, right: b69 };
    let mixed_result = Option.value_or(Map.get(table,mixed),0i);
    let big = Option.value_or(Map.get(table,b70),0i);
    Console.print("{small} {big} {mixed_result}");
    return ExitCode.Success;
}
"#,
    );
    let (program, sources) = lower(&source);
    let bytes = tero_wasm::emit(&program, &sources).unwrap();
    assert_eq!(frame::Node::new().run(&bytes), "1 70 70", "[types.map.key]");
}
