#[path = "support/frame.rs"]
mod frame;
mod support;

use frame::{Node, lower};
use std::cell::RefCell;
use tero_core::Program;

mod eval {
    include!("../../tero_lower/tests/ownership/eval.rs");

    use super::{Node, lower};
    #[test]
    fn suspension_at_random_depths_matches_the_evaluator() {
        let mut node = Node::stepping(0);
        for seed in 0..256 {
            let mut rng = generate::Seed(seed);
            let body = match seed % 4 {
                0 => rng.loops(),
                1 => rng.mappers(seed % 8 == 1, seed % 16 < 8),
                2 => rng.handling(),
                _ => rng.strings(),
            };
            let pure = generate::compile(&body);
            let expected = expected(&pure);
            let mut waiting = String::new();
            let body = body
                .replace("needs Store\n", "needs Store, Console\n")
                .replace(
                    "fails Broken\n",
                    if body.contains("needs Store") {
                        "fails Broken\n"
                    } else {
                        "needs Console\nfails Broken\n"
                    },
                );
            for line in body.lines() {
                if line.starts_with("fn ") && !line.starts_with("fn descend(") {
                    waiting.push_str("needs Console\n");
                }
                let trimmed = line.trim_start();
                if (trimmed.starts_with("let ") || trimmed.starts_with("return "))
                    && rng.next(3) == 0
                {
                    waiting.push_str(&format!("let _ = pause({}i);\n", rng.next(13)));
                }
                waiting.push_str(line);
                waiting.push('\n');
                if trimmed.starts_with("fn ") {
                    waiting.push_str(&format!("let _ = pause({}i);\n", rng.next(13)));
                }
            }
            let source = format!(
                r#"from "@tero/host" import {{ Console, native_console }};
type P = {{ x: Int, y: Int }};
type W = {{ inner: P }};
type Nest = {{ item: W }};
fn keep(p: P) -> () => P {{ return () => p; }}
effect Store {{ read() -> P; }}
handler holder(initial: P) -> Store {{
  read() {{ return initial; }}
}}
needs Store
fn fetch() -> P {{ return Store.read(); }}
type Broken = | Bad {{ code: Int }};
needs Console
fn pause(depth: Int) -> Int {{
  return match depth {{
    0i => {{
      let _ = Console.read_line();
      return 0i;
    }},
    _ => 1i + pause(depth - 1i),
  }};
}}
{waiting}
fn main() -> ExitCode {{
  with native_console();
  let result = sample();
  Console.print("{{result}}");
  return ExitCode.Success;
}}
"#
            );
            let (program, sources) = lower(&source);
            let bytes = tero_wasm::emit(&program, &sources)
                .unwrap_or_else(|e| panic!("seed {seed}: {e}\n{source}"));
            let result = node.run(&bytes);
            let (waits, actual) = result.split_once(':').unwrap();
            assert!(waits.parse::<usize>().unwrap() >= 2);
            assert_eq!(actual, expected.to_string(), "seed {seed}\n{source}");
        }
    }
    pub fn expected(program: &Program) -> i64 {
        run(program, generate::root(program, "sample"), false).unwrap()
    }
}

thread_local! {
    static NODE:RefCell<Node>=RefCell::new(Node::new());
}

fn project(source: &str) -> Program {
    let Some((body, _)) = source.split_once("fn main()") else {
        panic!("missing generated entry")
    };
    if !body.contains("// seed ") {
        return lower(source).0;
    }
    let main = r#"fn main() -> ExitCode {
  with native_console();
  let result = sample();
  Console.print("{result}");
  return ExitCode.Success;
}"#;
    let (program, sources) = lower(&format!(
        "from \"@tero/host\" import {{ Console, native_console }};\n{body}{main}"
    ));
    let expected = eval::expected(&program);
    let bytes = tero_wasm::emit(&program, &sources).unwrap_or_else(|err| panic!("{err}\n{source}"));
    let actual = NODE.with_borrow_mut(|node| node.run(&bytes));
    assert_eq!(
        actual,
        expected.to_string(),
        "[memory.value.semantics]\n{source}"
    );
    program
}
