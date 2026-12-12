"use strict";

function validate(value) {
  const remainder = value % 100;
  if (remainder === 100) throw { kind: "Rejected", value };
  return value * 2;
}

function check(value) {
  return validate(value) + 1;
}

function attempt(action) {
  try {
    return { ok: true, value: action() };
  } catch (error) {
    if (error !== null && typeof error === "object" && error.kind === "Rejected") return { ok: false, error };
    throw error;
  }
}

function tally(count) {
  let total = 0;
  let failures = 0;
  for (let index = count; index !== 0; index -= 1) {
    const outcome = attempt(() => check(index));
    if (outcome.ok) {
      total += outcome.value;
    } else {
      total -= outcome.error.value;
      failures += 1;
    }
  }
  return { total, failures };
}

function main() {
  const result = tally(300_000);
  console.log(`${result.total} ${result.failures}`);
}

main();
