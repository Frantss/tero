"use strict";

function fib(count) {
  if (count < 2) return count;
  return fib(count - 1) + fib(count - 2);
}

function main() {
  const total = fib(32);
  console.log(`${total}`);
}

main();
