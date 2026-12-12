"use strict";

function main() {
  const keys = [];
  for (let value = 0; value < 20_000; value += 1) keys.push(value);
  const copied = keys.reduce((items, key) => [...items, key * 2], []);
  const sum = copied.reduce((total, item) => total + item, 0);
  console.log(`${sum} ${copied.length}`);
}

main();
