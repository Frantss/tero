const { test, expect } = require("bun:test");
const runtime = require("./load.js");

const {
  PersistentMap, PersistentSet, missing, mapEmpty, mapInsert, mapMerge, mapGet, mapHas,
  mapRemove, mapSize, mapEntries, setEmpty, setInsert, setMerge, setHas, setRemove, setSize, setValues,
  decimal, hash,
} = runtime;

function findCollidingKeys() {
  let seed = 123456789;
  const next = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) | 0;
    return seed >>> 0;
  };
  const word = () => {
    let text = "";
    for (let index = 0; index < 8; index += 1) {
      text += String.fromCharCode(97 + ((next() >>> 8) % 26));
    }
    return text;
  };
  const seen = new Map();
  for (let index = 0; index < 300000; index += 1) {
    const key = word();
    const keyHash = hash(key);
    if (seen.has(keyHash)) return [seen.get(keyHash), key];
    seen.set(keyHash, key);
  }
  return null;
}

test("the empty map is empty", () => {
  expect(mapEmpty).toBeInstanceOf(PersistentMap);
  expect(mapSize(mapEmpty)).toBe(0);
  expect(mapEntries(mapEmpty)).toEqual([]);
  expect(mapGet(mapEmpty, "missing")).toBe(missing);
  expect(mapHas(mapEmpty, "missing")).toBe(false);
});

test("map insert, get, replace and remove are persistent", () => {
  const first = mapInsert(mapEmpty, "usd", 1);
  const second = mapInsert(first, "eur", 2);
  expect(mapSize(mapEmpty)).toBe(0);
  expect(mapSize(first)).toBe(1);
  expect(mapSize(second)).toBe(2);
  expect(mapGet(second, "usd")).toBe(1);
  expect(mapGet(second, "eur")).toBe(2);
  expect(mapHas(second, "gbp")).toBe(false);
  const replaced = mapInsert(second, "usd", 3);
  expect(mapGet(replaced, "usd")).toBe(3);
  expect(mapGet(second, "usd")).toBe(1);
  expect(mapSize(replaced)).toBe(2);
  const removed = mapRemove(replaced, "usd");
  expect(mapSize(removed)).toBe(1);
  expect(mapHas(removed, "usd")).toBe(false);
  expect(mapHas(replaced, "usd")).toBe(true);
  expect(mapRemove(removed, "usd")).toBe(removed);
});

test("map merge lets the right side win", () => {
  const left = mapInsert(mapInsert(mapEmpty, "a", 1), "b", 2);
  const right = mapInsert(mapInsert(mapEmpty, "b", 20), "c", 30);
  const merged = mapMerge(left, right);
  expect(mapSize(merged)).toBe(3);
  expect(mapGet(merged, "a")).toBe(1);
  expect(mapGet(merged, "b")).toBe(20);
  expect(mapGet(merged, "c")).toBe(30);
  expect(mapGet(left, "b")).toBe(2);
});

test("map entries have deterministic trie order", () => {
  const build = () => {
    let map = mapEmpty;
    for (const key of ["delta", "alpha", "charlie", "bravo"]) map = mapInsert(map, key, key.length);
    return map;
  };
  expect(mapEntries(build())).toEqual(mapEntries(build()));
  const other = build();
  expect(mapEntries(other).length).toBe(4);
  expect(new Set(mapEntries(other).map(([key]) => key))).toEqual(new Set(["delta", "alpha", "charlie", "bravo"]));
});

test("maps handle thousands of entries and share structure", () => {
  let map = mapEmpty;
  for (let key = 0; key < 5000; key += 1) {
    map = mapInsert(map, key, key * 2);
  }
  expect(mapSize(map)).toBe(5000);
  for (let key = 0; key < 5000; key += 1) {
    expect(mapGet(map, key)).toBe(key * 2);
  }
  const before = map;
  let removed = map;
  for (let key = 0; key < 2500; key += 1) {
    removed = mapRemove(removed, key);
  }
  expect(mapSize(removed)).toBe(2500);
  expect(mapSize(before)).toBe(5000);
  expect(mapHas(removed, 0)).toBe(false);
  expect(mapHas(before, 0)).toBe(true);
  expect(mapGet(removed, 3000)).toBe(6000);
  expect(mapEntries(removed).length).toBe(2500);
});

test("maps handle hash collisions", () => {
  const keys = findCollidingKeys();
  expect(keys).not.toBeNull();
  const [first, second] = keys;
  expect(hash(first)).toBe(hash(second));
  expect(first).not.toBe(second);
  const map = mapInsert(mapInsert(mapEmpty, first, "first"), second, "second");
  expect(mapSize(map)).toBe(2);
  expect(mapGet(map, first)).toBe("first");
  expect(mapGet(map, second)).toBe("second");
  const removed = mapRemove(map, first);
  expect(mapGet(removed, first)).toBe(missing);
  expect(mapGet(removed, second)).toBe("second");
  expect(mapSize(removed)).toBe(1);
});

test("equal keys replace each other", () => {
  const first = { id: 1, tags: ["a"] };
  const second = { tags: ["a"], id: 1 };
  const map = mapInsert(mapInsert(mapEmpty, first, "first"), second, "second");
  expect(mapSize(map)).toBe(1);
  expect(mapGet(map, first)).toBe("second");
  expect(mapGet(map, second)).toBe("second");
  const decimalMap = mapInsert(mapInsert(mapEmpty, decimal(250n, -2), "old"), decimal(25n, -1), "new");
  expect(mapSize(decimalMap)).toBe(1);
  expect(mapGet(decimalMap, decimal(250n, -2))).toBe("new");
});

test("sets hold unique values", () => {
  expect(setEmpty).toBeInstanceOf(PersistentSet);
  expect(setSize(setEmpty)).toBe(0);
  const first = setInsert(setEmpty, 1);
  const second = setInsert(setInsert(first, 2), 1);
  expect(setSize(first)).toBe(1);
  expect(setSize(second)).toBe(2);
  expect(setHas(second, 1)).toBe(true);
  expect(setHas(second, 2)).toBe(true);
  expect(setHas(second, 3)).toBe(false);
  const removed = setRemove(second, 1);
  expect(setSize(removed)).toBe(1);
  expect(setHas(removed, 1)).toBe(false);
  expect(setHas(second, 1)).toBe(true);
  expect(setValues(removed)).toEqual([2]);
});

test("set merge combines values", () => {
  const left = setInsert(setInsert(setEmpty, 1), 2);
  const right = setInsert(setInsert(setEmpty, 2), 3);
  const merged = setMerge(left, right);
  expect(setSize(merged)).toBe(3);
  expect(new Set(setValues(merged))).toEqual(new Set([1, 2, 3]));
});

test("sets use structural equality for values", () => {
  const set = setInsert(setEmpty, decimal(250n, -2));
  expect(setHas(set, decimal(25n, -1))).toBe(true);
  expect(setSize(setInsert(set, decimal(25n, -1)))).toBe(1);
  const objects = setInsert(setInsert(setEmpty, { id: 1 }), { id: 1 });
  expect(setSize(objects)).toBe(1);
});

test("sets handle thousands of values", () => {
  let set = setEmpty;
  for (let value = 0; value < 4000; value += 1) set = setInsert(set, value);
  expect(setSize(set)).toBe(4000);
  expect(setValues(set).length).toBe(4000);
  let removed = set;
  for (let value = 0; value < 2000; value += 1) removed = setRemove(removed, value);
  expect(setSize(removed)).toBe(2000);
  expect(setSize(set)).toBe(4000);
});
