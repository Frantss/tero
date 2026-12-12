"use strict";

function collect(count) {
  const items = [];
  for (let index = count; index !== 0; index -= 1) items.push(index);
  return items;
}

function main() {
  const items = collect(1_000_000);
  const sum = items.reduce((total, item) => total + item, 0);
  console.log(`${sum} ${items.length}`);
}

main();
