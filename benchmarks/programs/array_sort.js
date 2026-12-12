"use strict";

function main() {
  const items = [];
  for (let index = 0; index < 300_000; index += 1) items.push({ id: index, score: (index * 7919) % 100_003 });
  const sorted = items.slice().sort((left, right) => left.score - right.score);
  let checksum = 0;
  for (const item of sorted) checksum = (checksum * 31 + item.id) % 1_000_003;
  console.log(`${checksum}`);
}

main();
