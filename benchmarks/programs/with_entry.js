"use strict";

function shiftBy(amount) {
  return {
    apply(value) {
      return value + amount;
    },
  };
}

function shifted(offset, value) {
  return offset.apply(value);
}

function repeat(count, total) {
  for (let index = count; index !== 0; index -= 1) {
    const offset = shiftBy(index % 10);
    total += shifted(offset, index);
  }
  return total;
}

function main() {
  const total = repeat(1_000_000, 0);
  console.log(`${total}`);
}

main();
