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

function repeat(times, total) {
  for (; times !== 0; times -= 1) total += evenSteps(1_000, 0);
  return total;
}

function main() {
  const total = repeat(10_000, 0);
  console.log(`${total}`);
}

main();
