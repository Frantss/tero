"use strict";

function range(from, until) {
  const items = [];
  for (let value = from; value < until; value += 1) items.push(value);
  return items;
}

function cellKey(index) {
  return `${index % 300},${Math.trunc(index / 300)}`;
}

function markerKey(index) {
  const kind = index % 3;
  if (kind === 0) return "wall";
  if (kind === 1) return `door,${index % 50}`;
  return `key,${index % 40},${index % 30}`;
}

function main() {
  const indexes = range(0, 30_000);
  const costs = indexes.reduce((found, index) => found.set(cellKey(index), index), new Map());
  const markers = indexes.reduce((seen, index) => seen.add(markerKey(index)), new Set());
  const total = indexes.reduce((sum, index) => {
    const found = costs.get(cellKey(index));
    return found === undefined ? sum : sum + found;
  }, 0);
  console.log(`${total} ${costs.size} ${markers.size}`);
}

main();
