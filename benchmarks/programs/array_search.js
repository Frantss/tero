"use strict";

function range(from, until) {
  const items = [];
  for (let value = from; value < until; value += 1) items.push(value);
  return items;
}

function countMatches(numbers, round) {
  const limit = round + 500;
  const first = numbers.find((number) => number > limit) ?? 0;
  const anyLarge = numbers.some((number) => number > limit + 400);
  const allPositive = numbers.every((number) => number >= 0);
  const doubled = numbers.map((number) => number + limit);
  const large = doubled.filter((number) => number > 1000);
  const bonus = anyLarge && allPositive ? 1 : 0;
  return first + bonus + large.reduce((sum, number) => sum + number, 0);
}

function main() {
  const numbers = range(0, 1000);
  const rounds = range(0, 2000);
  const total = rounds.reduce((sum, round) => sum + countMatches(numbers, round), 0);
  console.log(`${total}`);
}

main();
