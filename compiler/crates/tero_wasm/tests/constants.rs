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
fn a_deep_constant_is_diagnosed_at_its_use_before_writing_the_static_image() {
    use tero_base::Value;
    let (mut program, sources) = lower(SPINE);
    let list = |n| {
        (0..n).fold(
            Value::Variant {
                index: 0,
                fields: vec![],
            },
            |tail, i| Value::Variant {
                index: 1,
                fields: vec![Value::Int(i), tail],
            },
        )
    };
    let position = program
        .constants
        .iter()
        .position(|c| c.name.ends_with("base"))
        .unwrap();
    program.constants[position].value = list(64);
    tero_wasm::emit(&program, &sources).unwrap();
    program.constants[position].value = list(100_000);
    let result = tero_wasm::emit(&program, &sources);
    let mut cursor = std::mem::replace(&mut program.constants[position].value, Value::Unit);
    while let Value::Variant { mut fields, .. } = cursor {
        let Some(tail) = fields.pop() else { break };
        cursor = tail;
    }
    assert!(
        matches!(
            result,
            Err(tero_wasm::EmitError::NotImplemented {
                feature: "constants nested more than 64 levels deep",
                span: Some(_)
            })
        ),
        "[memory.defect.memory]"
    );
}
