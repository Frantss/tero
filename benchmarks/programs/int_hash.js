"use strict";

function mix(state, index) {
  return (state * 31 + index) % 1_000_003;
}

function hashAll(count) {
  let state = 7;
  let checksum = 0;
  for (let remaining = count; remaining !== 0; remaining -= 1) {
    state = mix(state, remaining);
    checksum += state;
  }
  return checksum;
}

function main() {
  let total = 0;
  for (let rounds = 50; rounds !== 0; rounds -= 1) total += hashAll(100_000);
  console.log(`${total}`);
}

main();
