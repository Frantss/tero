"use strict";

const variable = { kind: "variable" };

function number(value) {
  return { kind: "number", value };
}

function add(left, right) {
  return { kind: "add", left, right };
}

function multiply(left, right) {
  return { kind: "multiply", left, right };
}

function negate(inner) {
  return { kind: "negate", inner };
}

function isNumber(expression, value) {
  return expression.kind === "number" && expression.value === value;
}

function simplify(expression) {
  switch (expression.kind) {
    case "add":
      if (isNumber(expression.left, 0)) return simplify(expression.right);
      if (isNumber(expression.right, 0)) return simplify(expression.left);
      return add(simplify(expression.left), simplify(expression.right));
    case "multiply":
      if (isNumber(expression.left, 1)) return simplify(expression.right);
      if (isNumber(expression.right, 1)) return simplify(expression.left);
      if (isNumber(expression.left, 0)) return number(0);
      return multiply(simplify(expression.left), simplify(expression.right));
    case "negate":
      if (expression.inner.kind === "negate") return simplify(expression.inner.inner);
      return negate(simplify(expression.inner));
    default:
      return expression;
  }
}

function evaluate(expression, value) {
  switch (expression.kind) {
    case "number":
      return expression.value;
    case "variable":
      return value;
    case "add":
      return evaluate(expression.left, value) + evaluate(expression.right, value);
    case "multiply":
      return evaluate(expression.left, value) * evaluate(expression.right, value);
    case "negate":
      return -evaluate(expression.inner, value);
  }
}

function program(seed) {
  const scaled = multiply(number(1), add(variable, number(seed)));
  const doubled = negate(negate(multiply(scaled, number(2))));
  const padded = add(number(0), add(doubled, number(0)));
  return add(padded, negate(multiply(variable, number(1))));
}

function run(count) {
  let total = 0;
  for (let index = count; index !== 0; index -= 1) {
    const simple = simplify(program(index % 7));
    total += evaluate(simple, index);
  }
  return total;
}

function main() {
  const total = run(200_000);
  console.log(`${total}`);
}

main();
