"use strict";

function compareValues(left, right) {
  if (left < right) return -1;
  if (left > right) return 1;
  return 0;
}

function sortBy(items, key) {
  return items.slice().sort((left, right) => compareValues(key(left), key(right)));
}

function checksum(items) {
  let result = 0;
  for (const item of items) result = (result * 31 + item.id) % 1_000_003;
  return result;
}

function main() {
  const items = [];
  for (let index = 0; index < 100_000; index += 1) {
    const score = (index * 7919) % 100_003;
    items.push({ id: index, score, name: `n${score}`, weight: score * 0.25 });
  }
  const byScore = sortBy(items, (item) => item.score);
  const byName = sortBy(items, (item) => item.name);
  const byWeight = sortBy(items, (item) => item.weight);
  console.log(`${checksum(byScore)} ${checksum(byName)} ${checksum(byWeight)}`);
}

main();
