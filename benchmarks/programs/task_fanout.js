"use strict";

function range(from, until) {
  const items = [];
  for (let value = from; value < until; value += 1) items.push(value);
  return items;
}

function work(seed) {
  return seed * 2 + 1;
}

async function fanOut() {
  const actions = range(0, 20_000).map((seed) => () => work(seed));
  const results = await Promise.all(actions.map(async (action) => action()));
  return results.reduce((sum, value) => sum + value, 0);
}

async function main() {
  const total = await fanOut();
  console.log(`${total}`);
}

return main();
