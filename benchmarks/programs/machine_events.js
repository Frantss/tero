"use strict";

const take = { kind: "take" };
const give = { kind: "give" };

function transition(state, event) {
  if (state.kind === "open") {
    if (event === take) {
      if (state.free > 0) return { kind: "open", free: state.free - 1 };
      return { kind: "refused", free: state.free };
    }
    return { kind: "open", free: state.free + 1 };
  }
  if (event === take) return { kind: "refused", free: state.free };
  return { kind: "open", free: state.free + 1 };
}

class Slots {
  constructor(size) {
    this.state = { kind: "open", free: size };
  }

  send(event) {
    this.state = transition(this.state, event);
    return this.state;
  }
}

function drive(slots, count) {
  let refusals = 0;
  for (let index = count; index !== 0; index -= 1) {
    const state = slots.send(index % 3 === 0 ? give : take);
    if (state.kind === "refused") refusals += 1;
  }
  return refusals;
}

function main() {
  const slots = new Slots(4);
  const refusals = drive(slots, 1_000_000);
  console.log(`${refusals}`);
}

main();
