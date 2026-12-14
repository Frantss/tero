#[path = "support/frame.rs"]
mod frame;
mod support;

use frame::{Node, lower};

const COLLECTIONS: &str = r#"from "@tero/host" import { Console, native_console };

type Item = { id: Int };
type Bad = | Invalid;
fn same<T>(left: Array<T>, right: Array<T>) -> Bool {
  return match left, right {
    [], [] => true,
    [a, ...l], [b, ...r] => match a == b { true => same(l, r), false => false },
    _, _ => false,
  };
}
fn item(n: Int) -> TYPE { return BUILD; }
fn key(a: TYPE) -> Int { return GET; }
fn ids(items: Array<TYPE>) -> Array<Int> {
  return Array.map(items, (a) => key(a));
}
fn maybe(a: Option<TYPE>) -> Int {
  return match a { Option.Some { value } => key(value), Option.None => -1i };
}
fn ok(a: TYPE) -> Result<TYPE, Bad> { return Result.Ok { value: a }; }
needs Console
fn check(name: String, pass: Bool) -> Unit {
  match pass { true => (), false => Console.print(name) };
}
needs Console
fn check_item(a: TYPE) -> Unit {
  match key(a) { 0i => Console.print("first"), TOP => Console.print("last"), _ => () };
}

fn main() -> ExitCode {
  with native_console();
  let n = COUNT;
  let range = Array.range(0i, n);
  let items = Array.map(range, (i) => item(i));
  let low = Array.range(0i, 100i);
  let high = Array.range(100i, n);
  let first = item(0i);
  let last = item(n - 1i);
  check("map", same(ids(items), range));
  check("empty", Array.is_empty(Array.empty<TYPE>()));
  check("length", Array.length(items) == n);
  check("first", maybe(Array.first(items)) == 0i);
  check("last", maybe(Array.last(items)) == n - 1i);
  check("get", maybe(Array.get(items, 99i)) == 99i);
  check("repeat", Array.length(Array.repeat(first, n)) == n);
  check("contains", Array.contains(items, last));
  check("find", maybe(Array.find(items, (a) => key(a) >= 100i)) == 100i);
  check("find index", Array.find_index(items, (a) => key(a) == n - 1i) == Option.Some { value: n - 1i });
  check("any", Array.any(items, (a) => key(a) < 3i));
  check("all", Array.all(items, (a) => key(a) < n));
  check("indexed", same(Array.map_indexed(items, (a, i) => key(a) - i), Array.repeat(0i, n)));
  check("filter", same(ids(Array.filter(items, (a) => key(a) < 100i)), low));
  check("flat map", same(ids(Array.flat_map(items, (a) => [a])), range));
  check("flatten", same(ids(Array.flatten([Array.take(items, 100i), Array.drop(items, 100i)])), range));
  check("reduce", Array.reduce(items, 0i, (s, a) => s + key(a)) == SUM);
  Array.each(items, (a) => check_item(a));
  check("reverse", same(ids(Array.reverse(items)), Array.reverse(range)));
  check("append", maybe(Array.last(Array.append(items, first))) == 0i);
  check("concat", Array.length(Array.concat(items, items)) == n + n);
  check("take", same(ids(Array.take(items, 100i)), low));
  check("drop", same(ids(Array.drop(items, 100i)), high));
  check("slice", same(ids(Array.slice(items, 23i, 52i)), Array.range(23i, 52i)));
  check("take while", same(ids(Array.take_while(items, (a) => key(a) < 100i)), low));
  check("drop while", same(ids(Array.drop_while(items, (a) => key(a) < 100i)), high));
  let parts = Array.partition(items, (a) => key(a) < 100i);
  check("partition", same(ids(parts.matching), low) and same(ids(parts.rest), high));
  check("zip", same(Array.zip_with(items, items, (a, b) => key(a) - key(b)), Array.repeat(0i, n)));
  check("sort", same(ids(Array.sort(Array.reverse(items), (a, b) => Int.compare(key(a), key(b)))), range));
  check("min", maybe(Array.min_by(items, (a, b) => Int.compare(key(a), key(b)))) == 0i);
  check("max", maybe(Array.max_by(items, (a, b) => Int.compare(key(a), key(b)))) == n - 1i);
  let results = Array.map(items, (a) => ok(a));
  let result = catch Result.all(results);
  check("result", match result { Result.Ok { value } => same(ids(value), range), Result.Err { error: Bad.Invalid } => false });
  let entries = Array.map(items, (a) => Entry { key: key(a), value: a });
  let map = Map.from_array(entries);
  check("map empty", Map.is_empty(Map.empty<Int, TYPE>()));
  check("map size", Map.size(map) == n);
  check("map get", maybe(Map.get(map, 99i)) == 99i);
  check("map has", Map.has(map, n - 1i));
  check("map insert", maybe(Map.get(Map.insert(map, 0i, last), 0i)) == n - 1i);
  check("map remove", not Map.has(Map.remove(map, 0i), 0i));
  check("keys", same(Map.keys(map), range));
  check("values", same(ids(Map.values(map)), range));
  check("entries", same(Map.entries(map), entries));
  check("map filter", same(Map.keys(Map.filter(map, (i, a) => i == key(a) and i < 100i)), low));
  check("merge", maybe(Map.get(Map.merge(map, #{ 0i: last }), 0i)) == n - 1i);
  let set = Set.from_array(items);
  let small = Set.from_array(Array.take(items, 100i));
  check("set", same(ids(Set.to_array(set)), range));
  check("set empty", Set.is_empty(Set.empty<TYPE>()));
  check("set size", Set.size(set) == n);
  check("contains", Set.contains(set, last));
  check("insert", Set.size(Set.insert(set, item(n))) == n + 1i);
  check("remove", not Set.contains(Set.remove(set, last), last));
  check("union", same(ids(Set.to_array(Set.union(small, set))), range));
  check("intersection", same(ids(Set.to_array(Set.intersection(set, small))), low));
  check("difference", same(ids(Set.to_array(Set.difference(set, small))), high));
  check("subset", Set.is_subset(small, set));
  let s = String.join(Array.map(items, (a) => match key(a) >= 0i { true => "a", false => "b" }), "");
  let padded = " {s} ";
  check("length", String.length(s) == n);
  check("empty", not String.is_empty(s));
  check("code points", same(String.code_points(s), Array.repeat("a", n)));
  check("string slice", String.slice(s, 1i, 3i) == "aa");
  check("contains", String.contains(s, "aa"));
  check("starts", String.starts_with(s, "a"));
  check("ends", String.ends_with(s, "a"));
  check("split", Array.length(String.split(s, "a")) == n + 1i);
  check("trim", String.trim(padded) == s);
  check("trim start", String.trim_start(padded) == "{s} ");
  check("trim end", String.trim_end(padded) == " {s}");
  check("upper", String.to_upper(s) == String.repeat("A", n));
  check("lower", String.to_lower(String.to_upper(s)) == s);
  check("replace", String.replace(s, "a", "z") == String.repeat("z", n));
  check("compare", String.compare(s, "b") == Ordering.Less);
  check("sum", Int.sum(ids(items)) == SUM);
  check("smallest", Int.smallest(ids(items)) == Option.Some { value: 0i });
  check("largest", Int.largest(ids(items)) == Option.Some { value: n - 1i });
  let floats = Array.map(items, (a) => Int.to_float(key(a)));
  check("integer text", Array.all(ids(items), (i) => Int.parse(Int.to_string(i)) == Option.Some { value: i }));
  check("float text", Array.all(floats, (x) => Float.parse(Float.to_string(x + 0.5f)) == Option.Some { value: x + 0.5f }));
  check("float sum", Float.sum(floats) == Int.to_float(SUM));
  check("float smallest", Float.smallest(floats) == Option.Some { value: 0.0f });
  check("float largest", Float.largest(floats) == Option.Some { value: Int.to_float(n - 1i) });
  let decimals = Array.map(items, (a) => Int.to_decimal(key(a)));
  check("decimal text", Array.all(decimals, (x) => Decimal.parse(Decimal.to_string(x)) == Option.Some { value: x }));
  check("decimal sum", Decimal.sum(decimals) == Int.to_decimal(SUM));
  return ExitCode.Success;
}
"#;

#[test]
fn collection_library_matches_integer_and_record_sequences() {
    let mut node = Node::new();
    for (ty, build, get, count, top, sum) in [
        ("Int", "n", "a", "10_000i", "9_999i", "49_995_000i"),
        (
            "Item",
            "Item { id: n }",
            "a.id",
            "1_000i",
            "999i",
            "499_500i",
        ),
    ] {
        let source = COLLECTIONS
            .replace("TYPE", ty)
            .replace("BUILD", build)
            .replace("GET", get)
            .replace("COUNT", count)
            .replace("TOP", top)
            .replace("SUM", sum);
        let (program, sources) = lower(&source);
        let bytes = tero_wasm::emit(&program, &sources).unwrap();
        assert_eq!(
            node.run(&bytes),
            "first|last",
            "[memory.value.semantics] {ty}"
        );
    }
}
