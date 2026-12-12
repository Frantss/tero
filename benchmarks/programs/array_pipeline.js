"use strict";

function range(from, until) {
  const items = [];
  for (let value = from; value < until; value += 1) items.push(value);
  return items;
}

function main() {
  const total = range(0, 1_000_000)
    .map((number) => number * 3)
    .filter((number) => number % 2 === 0)
    .reduce((sum, number) => sum + number, 0);
  console.log(`${total}`);
}

main();
