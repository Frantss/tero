use tero_core::{FunctionKind, HandlerKind};

use super::*;

const STORE: &str = r#"from "@tero/host" import { Console, native_console };

effect Store {
  get(key: String) -> Option<String>;
  put(key: String, value: String) -> Unit;
}

needs Console
handler tracing_store(prefix: String) -> Store {
  let tag = "{prefix}:";
  get(key) {
    Console.print("get {key}");
    return Option.Some { value: tag };
  }
  put(key, value) {
    Console.print("put {key}");
  }
  cleanup {
    Console.print("closing {prefix}");
  }
}

needs Store
fn remember() -> Option<String> {
  Store.put("a", "b");
  return Store.get("a");
}

fn main() -> ExitCode {
  with native_console();
  with tracing_store("cache");
  let found = remember();
  return ExitCode.Success;
}
"#;

#[test]
fn a_user_handler_has_setup_operations_in_slot_order_and_cleanup() {
    let program = lowered(STORE);
    snapshot("handler_store", &program);
    let handler = program
        .handlers
        .iter()
        .find(|h| h.name == "tracing_store")
        .expect("the handler");
    let HandlerKind::Defined {
        setup,
        operations,
        cleanup,
        ..
    } = &handler.kind
    else {
        panic!("a defined handler");
    };
    assert_eq!(operations.len(), 2);
    let names: Vec<&str> = operations
        .iter()
        .map(|f| program.function(*f).name.as_str())
        .collect();
    assert_eq!(names, vec!["tracing_store.get", "tracing_store.put"]);
    assert!(matches!(
        program.function(*setup).kind,
        FunctionKind::HandlerSetup(_)
    ));
    assert!(cleanup.is_some());
    let store = &program.capabilities[handler.capability.0 as usize];
    let slots: Vec<&str> = store.operations.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(slots, vec!["get", "put"]);
}

#[test]
fn a_function_that_needs_a_capability_receives_its_evidence_and_calls_through_it() {
    let program = lowered(STORE);
    let remember = program
        .functions
        .iter()
        .find(|f| f.name == "remember")
        .expect("remember");
    assert_eq!(remember.evidence.len(), 1);
    let text = tero_core::print_program(&program);
    assert!(text.contains("via param 0"), "{text}");
}

#[test]
fn a_handler_group_installs_its_lines_in_nested_regions() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

effect Log {
  line(text: String) -> Unit;
}

needs Console
handler console_log() -> Log {
  line(text) {
    Console.print(text);
  }
}

needs Console
handler everything() {
  with console_log();
}

fn main() -> ExitCode {
  with native_console();
  with everything();
  Log.line("hello");
  return ExitCode.Success;
}
"#,
    );
    snapshot("handler_group", &program);
}
