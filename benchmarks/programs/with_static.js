"use strict";

const increment = {
  apply(value) {
    return value + 1;
  },
};

function shifted(offset, value) {
  return offset.apply(value);
}

function repeat(count, total) {
  for (let index = count; index !== 0; index -= 1) {
    total += shifted(increment, index);
  }
  return total;
}

function main() {
  const total = repeat(1_000_000, 0);
  console.log(`${total}`);
}

main();
