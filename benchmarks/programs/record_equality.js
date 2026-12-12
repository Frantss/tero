"use strict";

const dot = { kind: "dot" };

function point(x, y) {
  return { x, y };
}

function segmentAt(index) {
  return {
    start: point(index % 10, index % 7),
    finish: point(index % 3, index % 5),
    label: "edge",
  };
}

function shapeAt(index) {
  const kind = index % 3;
  if (kind === 0) return dot;
  if (kind === 1) return { kind: "circle", center: point(index % 4, 1), radius: 2 };
  return { kind: "line", segment: segmentAt(index) };
}

function equalPoints(left, right) {
  return left.x === right.x && left.y === right.y;
}

function equalSegments(left, right) {
  return equalPoints(left.start, right.start) && equalPoints(left.finish, right.finish) && left.label === right.label;
}

function equalShapes(left, right) {
  if (left.kind !== right.kind) return false;
  switch (left.kind) {
    case "dot":
      return true;
    case "circle":
      return equalPoints(left.center, right.center) && left.radius === right.radius;
    default:
      return equalSegments(left.segment, right.segment);
  }
}

function main() {
  const target = segmentAt(37);
  const shapeTarget = { kind: "line", segment: segmentAt(41) };
  let total = 0;
  for (let index = 1_000_000; index !== 0; index -= 1) {
    if (equalSegments(segmentAt(index), target)) total += 1;
    if (equalShapes(shapeAt(index), shapeTarget)) total += 1;
  }
  console.log(`${total}`);
}

main();
