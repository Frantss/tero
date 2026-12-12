"use strict";

function sum(items) {
  let total = 0;
  for (const item of items) total += item;
  return total;
}

function main() {
  const numbers = [];
  for (let number = 0; number < 1_000_000; number += 1) numbers.push(number * 3);
  let total = 0;
  for (let round = 0; round < 30; round += 1) total += sum(numbers);
  console.log(`${total}`);
}

main();
