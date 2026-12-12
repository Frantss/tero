"use strict";

const leaf = { kind: "leaf" };

function build(depth, value) {
  if (depth === 0) return leaf;
  const left = build(depth - 1, value * 2);
  const right = build(depth - 1, value * 2 + 1);
  return { kind: "node", left, value, right };
}

function sum(tree) {
  if (tree.kind === "leaf") return 0;
  return sum(tree.left) + sum(tree.right) + tree.value;
}

function main() {
  const tree = build(20, 1);
  const total = sum(tree);
  console.log(`${total}`);
}

main();
