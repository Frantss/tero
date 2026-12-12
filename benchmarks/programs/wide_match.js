"use strict";

const done = { kind: "done" };
const halve = { kind: "halve" };
const double = { kind: "double" };
const negate = { kind: "negate" };
const increment = { kind: "increment" };
const decrement = { kind: "decrement" };
const reset = { kind: "reset" };
const skip = { kind: "skip" };
const counter = { kind: "counter" };
const accumulator = { kind: "accumulator" };

function step(instruction, rest) {
  return { kind: "step", instruction, rest };
}

function read(operand, machine) {
  switch (operand.kind) {
    case "constant":
      return operand.value;
    case "counter":
      return machine.counter;
    default:
      return machine.accumulator;
  }
}

function apply(instruction, machine) {
  const { accumulator, counter } = machine;
  switch (instruction.kind) {
    case "add":
      return { accumulator: accumulator + read(instruction.operand, machine), counter };
    case "subtract":
      return { accumulator: accumulator - read(instruction.operand, machine), counter };
    case "multiply":
      return { accumulator: (accumulator * read(instruction.operand, machine)) % 1_000_003, counter };
    case "halve":
      return { accumulator: Math.trunc(accumulator / 2), counter };
    case "double":
      return { accumulator: accumulator * 2, counter };
    case "negate":
      return { accumulator: -accumulator, counter };
    case "increment":
      return { accumulator, counter: counter + 1 };
    case "decrement":
      return { accumulator, counter: counter - 1 };
    case "reset":
      return { accumulator: 0, counter };
    default:
      return machine;
  }
}

function execute(program, machine) {
  while (program.kind === "step") {
    machine = apply(program.instruction, machine);
    program = program.rest;
  }
  return machine;
}

function build() {
  let program = step(skip, done);
  for (const instruction of [reset, decrement, negate, double, halve, { kind: "multiply", operand: accumulator }, { kind: "subtract", operand: counter }, { kind: "add", operand: counter }, { kind: "add", operand: { kind: "constant", value: 7 } }, increment]) {
    program = step(instruction, program);
  }
  return program;
}

function main() {
  const program = build();
  let machine = { accumulator: 1, counter: 0 };
  for (let rounds = 300_000; rounds !== 0; rounds -= 1) machine = execute(program, machine);
  console.log(`${machine.accumulator} ${machine.counter}`);
}

main();
