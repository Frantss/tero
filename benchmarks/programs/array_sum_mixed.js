"use strict";

function sum(items) {
  let total = 0;
  for (const item of items) total += item;
  return total;
}

function main() {
  const integers = [];
  const floats = [];
  for (let number = 0; number < 500_000; number += 1) {
    integers.push(number * 3);
    floats.push(number * 0.5);
  }
  let integerTotal = 0;
  let floatTotal = 0;
  for (let round = 0; round < 20; round += 1) integerTotal += sum(integers);
  for (let round = 0; round < 20; round += 1) floatTotal += sum(floats);
  console.log(`${integerTotal} ${floatTotal}.0`);
}

main();
