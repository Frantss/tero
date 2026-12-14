#[path = "support/frame.rs"]
mod frame;
mod support;

use frame::{Node, lower};
use std::cell::RefCell;
use tero_core::Program;

mod eval {
    include!("../../tero_lower/tests/ownership/eval.rs");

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
