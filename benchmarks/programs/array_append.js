"use strict";

function collect(count) {
  let items = [];
  for (let index = count; index !== 0; index -= 1) items = [...items, index];
  return items;
}

function collectRepeatedly(rounds) {
  let total = 0;
  for (let round = rounds; round !== 0; round -= 1) {
    const items = collect(2_000);
    total += items.reduce((sum, item) => sum + item, 0) + items.length;
  }
  return total;
}

function main() {
  const total = collectRepeatedly(100);
  console.log(`${total}`);
}

main();
