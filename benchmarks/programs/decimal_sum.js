"use strict";

const feeCents = 25;

function addPrices(count) {
  let totalCents = 0;
  for (let index = count; index !== 0; index -= 1) {
    const priceCents = index;
    totalCents += priceCents + feeCents;
  }
  return totalCents;
}

function formatCents(cents) {
  const whole = Math.trunc(cents / 100);
  const fraction = String(cents % 100).padStart(2, "0");
  return `${whole}.${fraction}`;
}

function main() {
  const totalCents = addPrices(1_000_000);
  console.log(formatCents(totalCents));
}

main();
