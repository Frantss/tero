"use strict";

function countDown(count) {
  let total = 0;
  for (let index = count; index !== 0; index -= 1) total += index;
  return total;
}

function main() {
  const total = countDown(10_000_000);
  console.log(`${total}`);
}

main();
