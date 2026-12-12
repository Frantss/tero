const { test, expect } = require("bun:test");
const runtime = require("./load.js");

const natives = runtime.natives;
const {
  some, none, mapEmpty, mapInsert, mapGet, setEmpty, setInsert,
  decimal, printDecimal, numberInt, numberFloat, numberDecimal, Panic,
} = runtime;

function drive(generator) {
  let step = generator.next();
  while (!step.done) step = generator.next(step.value);
  return step.value;
}

function waiting(transform) {
  return function* (evidence, ...values) {
    return transform(...values);
  };
}

test("every documented native exists", () => {
  const names = [
    "Array_length", "Array_is_empty", "Array_get", "Array_first", "Array_last",
    "Array_map", "Array_flat_map", "Array_filter", "Array_reduce", "Array_find", "Array_some",
    "Array_every", "Array_for_each", "Array_includes", "Array_sum", "Array_sort", "Array_first_by",
    "Array_index_by", "Array_reverse", "Array_take", "Array_drop", "Array_range",
    "Map_get", "Map_has", "Map_remove", "Map_size", "Map_keys", "Map_values", "Map_entries",
    "Set_has", "Set_remove", "Set_size", "Set_to_array",
    "Int_modulo", "Int_power", "Int_abs", "Int_parse",
    "Float_from_int", "Float_power", "Float_parse",
    "Decimal_from_int", "Decimal_round_down", "Decimal_round_up", "Decimal_round_half_even", "Decimal_parse",
    "NonZero_of", "String_length", "String_is_empty", "String_split", "String_join", "String_trim",
    "String_contains", "String_starts_with", "String_ends_with", "String_to_upper", "String_to_lower",
    "Instant_parse",
    "Array_map$waits", "Array_flat_map$waits", "Array_filter$waits", "Array_reduce$waits",
    "Array_find$waits", "Array_some$waits", "Array_every$waits", "Array_for_each$waits",
  ];
  for (const name of names) expect(typeof natives[name]).toBe("function");
});

test("Array queries", () => {
  expect(natives.Array_length([1, 2, 3])).toBe(3);
  expect(natives.Array_is_empty([])).toBe(true);
  expect(natives.Array_is_empty([1])).toBe(false);
  expect(natives.Array_get([10, 20], 1)).toEqual(some(20));
  expect(natives.Array_get([10, 20], 0)).toEqual(some(10));
  expect(natives.Array_get([10, 20], -1)).toBe(none);
  expect(natives.Array_get([10, 20], 2)).toBe(none);
  expect(natives.Array_get([10, 20], 2n ** 40n)).toBe(none);
  expect(natives.Array_first([10, 20])).toEqual(some(10));
  expect(natives.Array_first([])).toBe(none);
  expect(natives.Array_last([10, 20])).toEqual(some(20));
  expect(natives.Array_last([])).toBe(none);
});

test("Array map, flat_map and filter", () => {
  expect(natives.Array_map([1, 2, 3], (value) => value * 2)).toEqual([2, 4, 6]);
  expect(drive(natives.Array_map$waits(undefined, [1, 2, 3], waiting((value) => value * 2)))).toEqual([2, 4, 6]);
  expect(natives.Array_map([1, 2], waiting((value) => value + 1))).toEqual([2, 3]);
  expect(natives.Array_flat_map([1, 2], (value) => [value, value])).toEqual([1, 1, 2, 2]);
  expect(drive(natives.Array_flat_map$waits(undefined, [1, 2], waiting((value) => [value, value])))).toEqual([1, 1, 2, 2]);
  expect(natives.Array_filter([1, 2, 3, 4], (value) => value % 2 === 0)).toEqual([2, 4]);
  expect(drive(natives.Array_filter$waits(undefined, [1, 2, 3, 4], waiting((value) => value % 2 === 0)))).toEqual([2, 4]);
});

test("Array reduce, find, some, every and for_each", () => {
  expect(natives.Array_reduce([1, 2, 3], 0, (total, value) => total + value)).toBe(6);
  expect(drive(natives.Array_reduce$waits(undefined, [1, 2, 3], 0, waiting((total, value) => total + value)))).toBe(6);
  expect(natives.Array_find([1, 2, 3], (value) => value > 1)).toEqual(some(2));
  expect(natives.Array_find([1, 2, 3], (value) => value > 5)).toBe(none);
  expect(drive(natives.Array_find$waits(undefined, [1, 2, 3], waiting((value) => value > 1)))).toEqual(some(2));
  expect(natives.Array_some([1, 2, 3], (value) => value === 2)).toBe(true);
  expect(natives.Array_some([1, 2, 3], (value) => value === 9)).toBe(false);
  expect(drive(natives.Array_some$waits(undefined, [1, 2, 3], waiting((value) => value === 2)))).toBe(true);
  expect(natives.Array_every([2, 4], (value) => value % 2 === 0)).toBe(true);
  expect(natives.Array_every([2, 3], (value) => value % 2 === 0)).toBe(false);
  expect(drive(natives.Array_every$waits(undefined, [2, 4], waiting((value) => value % 2 === 0)))).toBe(true);
  const visited = [];
  expect(natives.Array_for_each([1, 2], (value) => visited.push(value))).toBe(undefined);
  expect(visited).toEqual([1, 2]);
  drive(natives.Array_for_each$waits(undefined, [1, 2], waiting((value) => visited.push(value + 10))));
  expect(visited).toEqual([1, 2, 11, 12]);
});

test("Array includes uses structural equality", () => {
  expect(natives.Array_includes([1, 2, 3], 2)).toBe(true);
  expect(natives.Array_includes([1, 2, 3], 4)).toBe(false);
  expect(natives.Array_includes([decimal(250n, -2)], decimal(25n, -1))).toBe(true);
  expect(natives.Array_includes([{ id: 1, tags: ["a"] }], { tags: ["a"], id: 1 })).toBe(true);
});

test("Array sum uses the numeric witness", () => {
  expect(natives.Array_sum(numberInt, [1, 2, 3])).toBe(6);
  expect(natives.Array_sum(numberInt, [])).toBe(0);
  expect(natives.Array_sum(numberInt, [9007199254740991, 1])).toBe(9007199254740992n);
  expect(natives.Array_sum(numberFloat, [0.5, 0.25])).toBe(0.75);
  expect(printDecimal(natives.Array_sum(numberDecimal, [decimal(15n, -1), decimal(25n, -1)]))).toBe("4.0");
});

test("Array sort is stable and sorts by key", () => {
  const items = [{ id: 1, key: 1 }, { id: 2, key: 0 }, { id: 3, key: 1 }];
  const sorted = natives.Array_sort(runtime.compareInt, items, (item) => item.key);
  expect(sorted.map((item) => item.id)).toEqual([2, 1, 3]);
  expect(items.map((item) => item.id)).toEqual([1, 2, 3]);
  expect(natives.Array_sort(runtime.compareInt, [3, 1, 2], (value) => value)).toEqual([1, 2, 3]);
  expect(natives.Array_sort(runtime.compareInt, [], (value) => value)).toEqual([]);
});

test("Array first_by and index_by", () => {
  const items = [{ id: 1, key: 2 }, { id: 2, key: 1 }, { id: 3, key: 1 }];
  expect(natives.Array_first_by(runtime.compareInt, items, (item) => item.key)).toEqual(some({ id: 2, key: 1 }));
  expect(natives.Array_first_by(runtime.compareInt, [], (item) => item.key)).toBe(none);
  const indexed = natives.Array_index_by([{ id: 1 }, { id: 1, last: true }, { id: 2 }], (item) => item.id);
  expect(runtime.mapSize(indexed)).toBe(2);
  expect(runtime.mapGet(indexed, 1)).toEqual({ id: 1, last: true });
  expect(runtime.mapGet(indexed, 2)).toEqual({ id: 2 });
});

test("Array reverse, take, drop and range", () => {
  expect(natives.Array_reverse([1, 2, 3])).toEqual([3, 2, 1]);
  expect(natives.Array_take([1, 2, 3], 2)).toEqual([1, 2]);
  expect(natives.Array_take([1, 2, 3], -1)).toEqual([]);
  expect(natives.Array_take([1, 2, 3], 10)).toEqual([1, 2, 3]);
  expect(natives.Array_drop([1, 2, 3], 2)).toEqual([3]);
  expect(natives.Array_drop([1, 2, 3], -1)).toEqual([1, 2, 3]);
  expect(natives.Array_drop([1, 2, 3], 10)).toEqual([]);
  expect(natives.Array_range(1, 5)).toEqual([1, 2, 3, 4]);
  expect(natives.Array_range(5, 1)).toEqual([]);
  expect(natives.Array_range(5, 5)).toEqual([]);
});

test("Map natives", () => {
  const map = mapInsert(mapInsert(mapEmpty, "a", 1), "b", 2);
  expect(natives.Map_get(map, "a")).toEqual(some(1));
  expect(natives.Map_get(map, "c")).toBe(none);
  expect(natives.Map_has(map, "b")).toBe(true);
  expect(natives.Map_has(map, "c")).toBe(false);
  expect(natives.Map_size(map)).toBe(2);
  expect(natives.Map_keys(map).sort()).toEqual(["a", "b"]);
  expect(natives.Map_values(map).sort()).toEqual([1, 2]);
  const entries = natives.Map_entries(map);
  expect(entries.length).toBe(2);
  expect(entries.map((entry) => entry.key).sort()).toEqual(["a", "b"]);
  expect(entries.find((entry) => entry.key === "a")).toEqual({ key: "a", value: 1 });
  const removed = natives.Map_remove(map, "a");
  expect(natives.Map_size(removed)).toBe(1);
  expect(natives.Map_has(removed, "a")).toBe(false);
  const undefinedMap = mapInsert(mapEmpty, "unit", undefined);
  expect(natives.Map_has(undefinedMap, "unit")).toBe(true);
  expect(natives.Map_get(undefinedMap, "unit")).toEqual(some(undefined));
});

test("Set natives", () => {
  const set = setInsert(setInsert(setEmpty, 1), 2);
  expect(natives.Set_has(set, 1)).toBe(true);
  expect(natives.Set_has(set, 3)).toBe(false);
  expect(natives.Set_size(set)).toBe(2);
  expect(natives.Set_to_array(set).sort()).toEqual([1, 2]);
  const removed = natives.Set_remove(set, 1);
  expect(natives.Set_size(removed)).toBe(1);
  expect(natives.Set_has(removed, 1)).toBe(false);
});

test("Int natives", () => {
  expect(natives.Int_modulo(-7, 2)).toBe(1);
  expect(natives.Int_modulo(7, -2)).toBe(-1);
  expect(natives.Int_power(2, 10)).toBe(1024);
  expect(() => natives.Int_power(2, -1)).toThrow(Panic);
  expect(natives.Int_abs(-4)).toBe(4);
  expect(natives.Int_abs(-9007199254740992n)).toBe(9007199254740992n);
  expect(natives.Int_parse("42")).toEqual(some(42));
  expect(natives.Int_parse("-0012")).toEqual(some(-12));
  expect(natives.Int_parse("9007199254740992")).toEqual(some(9007199254740992n));
  expect(natives.Int_parse("4.2")).toBe(none);
  expect(natives.Int_parse("abc")).toBe(none);
  expect(natives.Int_parse("")).toBe(none);
});

test("Float natives", () => {
  expect(natives.Float_from_int(3)).toBe(3);
  expect(natives.Float_from_int(9007199254740992n)).toBe(9007199254740992);
  expect(natives.Float_power(2, 10)).toBe(1024);
  expect(natives.Float_parse("3.14")).toEqual(some(3.14));
  expect(natives.Float_parse("-1e3")).toEqual(some(-1000));
  expect(natives.Float_parse("1e309")).toBe(none);
  expect(natives.Float_parse("3.")).toBe(none);
  expect(natives.Float_parse("inf")).toBe(none);
});

test("Decimal natives", () => {
  expect(natives.Decimal_from_int(5)).toEqual(decimal(5n, 0));
  expect(printDecimal(natives.Decimal_round_down(decimal(255n, -2), 1))).toBe("2.5");
  expect(printDecimal(natives.Decimal_round_up(decimal(255n, -2), 1))).toBe("2.6");
  expect(printDecimal(natives.Decimal_round_half_even(decimal(255n, -2), 1))).toBe("2.6");
  expect(natives.Decimal_parse("12.50")).toEqual(some(decimal(1250n, -2)));
  expect(natives.Decimal_parse("-0.05")).toEqual(some(decimal(-5n, -2)));
  expect(natives.Decimal_parse("12")).toEqual(some(decimal(12n, 0)));
  expect(natives.Decimal_parse("1e3")).toBe(none);
  expect(natives.Decimal_parse("x")).toBe(none);
});

test("NonZero.of uses the numeric witness", () => {
  expect(natives.NonZero_of(numberInt, 0)).toBe(none);
  expect(natives.NonZero_of(numberInt, 5)).toEqual(some(5));
  expect(natives.NonZero_of(numberInt, 9007199254740992n)).toEqual(some(9007199254740992n));
  expect(natives.NonZero_of(numberFloat, 0)).toBe(none);
  expect(natives.NonZero_of(numberFloat, 0.5)).toEqual(some(0.5));
  expect(natives.NonZero_of(numberDecimal, decimal(0n, -2))).toBe(none);
  expect(natives.NonZero_of(numberDecimal, decimal(5n, -1))).toEqual(some(decimal(5n, -1)));
});

test("String natives", () => {
  expect(natives.String_length("abc")).toBe(3);
  expect(natives.String_length("a😀")).toBe(2);
  expect(natives.String_is_empty("")).toBe(true);
  expect(natives.String_is_empty("a")).toBe(false);
  expect(natives.String_split("a,b,c", ",")).toEqual(["a", "b", "c"]);
  expect(natives.String_split("a😀", "")).toEqual(["a", "😀"]);
  expect(natives.String_join(["a", "b"], "-")).toBe("a-b");
  expect(natives.String_trim("  a  ")).toBe("a");
  expect(natives.String_contains("hello", "ell")).toBe(true);
  expect(natives.String_contains("hello", "x")).toBe(false);
  expect(natives.String_starts_with("hello", "he")).toBe(true);
  expect(natives.String_starts_with("hello", "lo")).toBe(false);
  expect(natives.String_ends_with("hello", "lo")).toBe(true);
  expect(natives.String_ends_with("hello", "he")).toBe(false);
  expect(natives.String_to_upper("abc")).toBe("ABC");
  expect(natives.String_to_lower("ABC")).toBe("abc");
});

test("Instant.parse reads ISO 8601 in UTC", () => {
  expect(natives.Instant_parse("2027-01-01T00:00")).toEqual(some(Date.UTC(2027, 0, 1)));
  expect(natives.Instant_parse("2027-01-01T00:00Z")).toEqual(some(Date.UTC(2027, 0, 1)));
  expect(natives.Instant_parse("2027-01-01T00:00:30")).toEqual(some(Date.UTC(2027, 0, 1, 0, 0, 30)));
  expect(natives.Instant_parse("2027-01-01T00:00:30.250Z")).toEqual(some(Date.UTC(2027, 0, 1, 0, 0, 30, 250)));
  expect(natives.Instant_parse("2027-02-30T00:00")).toBe(none);
  expect(natives.Instant_parse("2027-01-01T25:00")).toBe(none);
  expect(natives.Instant_parse("2027-01-01T00:00:00+01:00")).toBe(none);
  expect(natives.Instant_parse("not a date")).toBe(none);
});
