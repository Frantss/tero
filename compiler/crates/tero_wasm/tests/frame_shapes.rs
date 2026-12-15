#[path = "support/frame.rs"]
mod frame;

use frame::{Node, lower};

const SHAPES: &[(&str, &str, &str)] = &[
    ("Int", "n", "item"),
    ("String", "\"s{n}\"", "String.length(item)"),
    ("Point", "Point { x: n }", "item.x"),
    ("Array<Int>", "[n, n]", "Array.length(item)"),
    ("() => Int", "() => n", "item()"),
    (
        "Option<String>",
        "Option.Some { value: \"o{n}\" }",
        "match item { Option.Some { value } => String.length(value), Option.None => 0i }",
    ),
    (
        "Address<Counter>",
        "Counter.start()",
        "match catch Counter.snapshot(item) { Result.Ok { value: _ } => 1i, Result.Err { error: MachineEnded.Ended } => 0i }",
    ),
];

const TEMPLATE: &str = r#"from "@tero/host" import { Console, native_console };
type Point = { x: Int };
type Ping = | Ping;
machine Counter() -> Machine<Unit, Ping, Never> {
  start state Idle {
    on Ping.Ping => stay;
  }
}
NEEDSfn grow(n: Int, built: Array<ITEM>) -> Array<ITEM> {
  return match n {
    0i => built,
    _ => grow(n - 1i, Array.append(built, MAKE)),
  };
}
NEEDSfn measure(item: ITEM) -> Int {
  return READ;
}
fn main() -> ExitCode {
  with native_console();
RUN  let items = grow(300i, []);
  let first = match Array.first(items) { Option.Some { value } => measure(value), Option.None => -1i };
  let count = Array.length(items);
  Console.print("{count} {first}");
  return ExitCode.Success;
}
"#;

#[test]
fn every_item_shape_appends_in_a_tail_loop() {
    let mut node = Node::new();
    for &(item, make, read) in SHAPES {
        let machine = item.contains("Counter");
        let source = TEMPLATE
            .replace("NEEDS", if machine { "needs Counter\n" } else { "" })
            .replace(
                "RUN",
                if machine {
                    "  with Counter.run();\n"
                } else {
                    ""
                },
            )
            .replace("ITEM", item)
            .replace("MAKE", make)
            .replace("READ", read);
        let (program, sources) = lower(&source);
        let bytes = tero_wasm::emit(&program, &sources)
            .unwrap_or_else(|e| panic!("[memory.reuse.in_place] {item}: {e}"));
        let output = node.run(&bytes);
        assert!(
            output.starts_with("300 "),
            "[memory.value.semantics] {item}: {output}"
        );
    }
}

const STALE: &str = r#"from "@tero/host" import { Console, native_console };

type PokeEvent =
  | Poke;

machine Pokeable() -> Machine<Unit, PokeEvent, Never> {
  start state Quiet {
    on PokeEvent.Poke => Poked;
  }

  state Poked {
    on PokeEvent.Poke => stay;
  }
}

needs Pokeable
fn start_many(remaining: Int, found: Array<Address<Pokeable>>) -> Array<Address<Pokeable>> {
  return match remaining == 0i {
    true => found,
    false => {
      let one = with Pokeable.run() {
        return Pokeable.start();
      };
      return start_many(remaining - 1i, Array.append(found, one));
    },
  };
}

needs Pokeable
fn poke(address: Address<Pokeable>) -> Bool {
  let sent = catch Pokeable.send(address, PokeEvent.Poke);
  return sent == Result.Err { error: MachineEnded.Ended };
}

needs Pokeable
fn name_of(address: Address<Pokeable>) -> String {
  let seen = catch Pokeable.snapshot(address);
  return match seen {
    Result.Ok { value } => match value.state {
      Pokeable.Quiet => "quiet",
      Pokeable.Poked => "poked",
    },
    Result.Err { error: MachineEnded.Ended } => "ended",
  };
}

fn main() -> ExitCode {
  with native_console();
  with Pokeable.run();
  let olds = start_many(COUNT, []);
  let live = Pokeable.start();
  let ended = Array.length(Array.filter(olds, (old) => poke(old)));
  let first = name_of(Option.value_or(Array.first(olds), live));
  let last = name_of(Option.value_or(Array.last(olds), live));
  let now = name_of(live);
  Console.print("{ended} {first} {last} {now}");
  return ExitCode.Success;
}
"#;

#[test]
fn addresses_appended_in_a_tail_loop_compile_and_stay_valid_after_their_regions_end() {
    let (program, sources) = lower(&STALE.replace("COUNT", "10_000i"));
    let bytes = tero_wasm::emit(&program, &sources)
        .unwrap_or_else(|e| panic!("[memory.reuse.in_place] {e}"));
    let output = Node::new().run(&bytes);
    assert!(
        output == "10000 ended ended quiet"
            || output.contains("\"undecided\":{\"rule\":\"machines.capability.other_region\""),
        "[machines.capability.other_region] {output}"
    );
}
