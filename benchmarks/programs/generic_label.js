"use strict";

function label(name, value) {
  return `${name}: ${value}`;
}

function main() {
  const labels = [];
  for (let index = 0; index < 500_000; index += 1) labels.push(label("item", index));
  let total = 0;
  for (const text of labels) total += [...text].length;
  console.log(`${total}`);
}

main();
