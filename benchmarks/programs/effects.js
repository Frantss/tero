"use strict";

function countUp() {
  return {
    bump(value) {
      return value + 1;
    },
  };
}

function spin(counter, count) {
  let total = 0;
  for (let index = count; index !== 0; index -= 1) total = counter.bump(total);
  return total;
}

function main() {
  const counter = countUp();
  const total = spin(counter, 10_000_000);
  console.log(`${total}`);
}

main();
