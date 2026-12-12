"use strict";

function label(name, value) {
  return `${name}: ${value}`;
}

function lengthTotal(labels) {
  let total = 0;
  for (const text of labels) total += [...text].length;
  return total;
}

function main() {
  const integerLabels = [];
  const floatLabels = [];
  const textLabels = [];
  const flagLabels = [];
  for (let index = 0; index < 100_000; index += 1) integerLabels.push(label("integer", index));
  for (let index = 0; index < 100_000; index += 1) floatLabels.push(label("float", index + 0.5));
  for (let index = 0; index < 100_000; index += 1) textLabels.push(label("text", "value"));
  for (let index = 0; index < 100_000; index += 1) flagLabels.push(label("flag", index > 50_000));
  const total = lengthTotal(integerLabels) + lengthTotal(floatLabels) + lengthTotal(textLabels) + lengthTotal(flagLabels);
  console.log(`${total}`);
}

main();
