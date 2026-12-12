"use strict";

function range(from, until) {
  const items = [];
  for (let value = from; value < until; value += 1) items.push(value);
  return items;
}

function main() {
  const keys = range(0, 100_000);
  const squares = keys.reduce((found, key) => found.set(key, key * 3), new Map());
  const buckets = keys.reduce((seen, key) => seen.add(key % 1000), new Set());
  const total = keys.reduce((sum, key) => {
    const found = squares.get(key);
    return found === undefined ? sum : sum + found;
  }, 0);
  console.log(`${total} ${squares.size} ${buckets.size}`);
}

main();
