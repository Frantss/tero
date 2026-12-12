"use strict";

function* produce(current, limit) {
  while (current <= limit) {
    yield current;
    current += 1;
  }
}

function* keepOddTripled(feed) {
  for (const value of feed) {
    if (value % 2 === 1) yield value * 3;
  }
}

function sumPulled(feed) {
  let total = 0;
  for (const value of feed) total += value;
  return total;
}

function main() {
  const total = sumPulled(keepOddTripled(produce(1, 300_000)));
  console.log(`${total}`);
}

main();
