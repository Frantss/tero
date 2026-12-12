"use strict";

function evenSteps(count, total) {
  let state = 0;
  while (true) {
    if (state === 0) {
      if (count === 0) return total;
      total += count;
      count -= 1;
      state = 1;
    } else {
      if (count === 0) return total;
      total += 1;
      count -= 1;
      state = 0;
    }
  }
}

function main() {
  const total = evenSteps(10_000_000, 0);
  console.log(`${total}`);
}

main();
