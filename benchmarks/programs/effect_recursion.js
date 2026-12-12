"use strict";

function addOne() {
  return {
    tick(value) {
      return value + 1;
    },
  };
}

function climb(tickEffect, depth) {
  if (depth < 2) return depth;
  const left = climb(tickEffect, depth - 1);
  const right = climb(tickEffect, depth - 2);
  return tickEffect.tick(left + right);
}

function main() {
  const tickEffect = addOne();
  const total = climb(tickEffect, 30);
  console.log(`${total}`);
}

main();
