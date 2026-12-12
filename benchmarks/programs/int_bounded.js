"use strict";

function countDown(count) {
  let total = 0;
  for (let index = count; index !== 0; index -= 1) total += index;
  return total;
}

function main() {
  let total = 0;
  for (let rounds = 200; rounds !== 0; rounds -= 1) total += countDown(100_000);
  console.log(`${total}`);
}

main();
