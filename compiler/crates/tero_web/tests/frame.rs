mod support;

use support::*;

fn check(name: &str, source: &str, expected: &str) {
    let mut project = program("hello");
    project.insert("app/main.tero", source);
    let run = run_everywhere(name, &compile_valid(&project));
    assert_eq!(run.stdout, expected, "[memory.copy.invisible]");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn captured_collections_keep_the_index_and_their_nested_values() {
    check(
        "frame-indexed",
        r#"from "@tero/host" import { Console, native_console };

type Row = { label: String };

fn lookup(prefix: String) -> (String) => String {
  let key = "{prefix}9";
  let names = #["a", "b", "c", "d", "e", "f", "g", "h", key];
  let row = Row { label: "{prefix}!" };
  let rows = #{ "a": row, "b": row, "c": row, "d": row, "e": row, "f": row, "g": row, "h": row, key: row };
  return (name) => match Map.get(rows, name) {
    Option.Some { value } => String.join(Set.to_array(names), value.label),
    Option.None => "missing",
  };
}

fn main() -> ExitCode {
  with native_console();
  let read = lookup("x");
  Console.print(read("x9"));
  Console.print(read("other"));
  return ExitCode.Success;
}
"#,
        "ax!bx!cx!dx!ex!fx!gx!hx!x9\nmissing\n",
    );
}
