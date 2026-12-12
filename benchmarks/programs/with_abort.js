"use strict";

function guarded(value) {
  if (value < 0) throw { kind: "Rejected", value };
  return value + 1;
}

function attemptGuarded(value) {
  try {
    return { ok: true, value: guarded(value) };
  } catch (error) {
    if (error !== null && typeof error === "object" && error.kind === "Rejected") return { ok: false, error };
    throw error;
  }
}

function repeat(count, total) {
  for (let index = count; index !== 0; index -= 1) {
    const outcome = attemptGuarded(index);
    if (outcome.ok) total += outcome.value;
    else total -= outcome.error.value;
  }
  return total;
}

function main() {
  const total = repeat(1_000_000, 0);
  console.log(`${total}`);
}

main();
