use tero_core::{FunctionKind, HandlerKind};

mod support;

use support::*;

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

#[test]
fn one_handler_for_two_tags_gives_two_handlers_with_their_own_operation_tables() {
    let program = lowered(
        r#"type Primary = {};
type Replica = {};

effect Db {
  find(id: Int) -> Int;
}

handler memory_db(base: Int) -> Db {
  find(id) {
    return base + id;
  }
}

needs Db<Primary>, Db<Replica>
fn read_both() -> Int {
  let first = Db<Primary>.find(1i);
  let second = Db<Replica>.find(2i);
  return first + second;
}

fn main() -> ExitCode {
  with memory_db(10i) for Db<Primary>;
  with memory_db(20i) for Db<Replica>;
  let total = read_both();
  return ExitCode.Failure { code: total };
}
"#,
    );
    snapshot("handler_tags", &program);
    assert_eq!(program.capabilities.len(), 2);
    assert_eq!(program.capabilities[0].tag.as_deref(), Some("Primary"));
    assert_eq!(program.capabilities[1].tag.as_deref(), Some("Replica"));
    assert_eq!(program.handlers.len(), 2);
    assert_ne!(
        program.handlers[0].capability,
        program.handlers[1].capability
    );
}

#[test]
fn a_generic_operation_gets_one_slot_per_type_arguments_sorted_by_declaration() {
    let program = lowered(
        r#"effect Store {
  put(key: String) -> Unit;
  get<T>(key: String) -> Option<T>;
}

handler empty_store() -> Store {
  put(key) {
    let copy = "{key}";
  }
  get(key) {
    return Option.None;
  }
}

needs Store
fn read() -> Int {
  Store.put("a");
  let text = Store.get<String>("a");
  let number = Store.get<Int>("b");
  return 1i;
}

fn main() -> ExitCode {
  with empty_store();
  let value = read();
  return ExitCode.Failure { code: value };
}
"#,
    );
    snapshot("handler_generic_operation", &program);
    let slots: Vec<(String, u32)> = program.capabilities[0]
        .operations
        .iter()
        .map(|o| (o.name.clone(), o.declaration_index))
        .collect();
    assert_eq!(
        slots,
        vec![
            ("put".to_string(), 0),
            ("get".to_string(), 1),
            ("get".to_string(), 1)
        ]
    );
    let HandlerKind::Defined { operations, .. } = &program.handlers[0].kind else {
        panic!("a defined handler");
    };
    assert_eq!(operations.len(), 3);
}

#[test]
fn a_two_line_handler_group_nests_its_lines_in_order_with_the_group_arguments() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

effect Log {
  line(text: String) -> Unit;
}

effect Clockwork {
  tick() -> Int;
}

needs Console
handler console_log(prefix: String) -> Log {
  line(text) {
    Console.print("{prefix}{text}");
  }
}

handler fixed_clockwork(value: Int) -> Clockwork {
  tick() {
    return value;
  }
}

needs Console
handler everything(prefix: String, start: Int) {
  with console_log(prefix);
  with fixed_clockwork(start);
}

fn main() -> ExitCode {
  with native_console();
  with everything("> ", 7i);
  Log.line("hello");
  let now = Clockwork.tick();
  return ExitCode.Failure { code: now };
}
"#,
    );
    snapshot("handler_group_two_lines", &program);
    let text = tero_core::print_program(&program);
    let first = text.find("with r1 h1(\"> \")").expect("the first line");
    let second = text.find("with r2 h2(7i)").expect("the second line");
    assert!(first < second);
}

#[test]
fn a_closure_cannot_take_an_installed_handler_out_of_its_region() {
    use tero_base::BuildMode;
    use tero_driver::{Stop, compile};
    let mut files = read_program("hello");
    files.insert(
        "app/main.tero",
        r#"from "@tero/host" import { Console, native_console };

effect Greeter { greet(text: String) -> Unit; }
needs Console
handler console_greeter() -> Greeter {
  greet(text) { Console.print(text); }
}
fn main() -> ExitCode {
  with native_console();
  let f = with console_greeter() { return () => Greeter.greet("late"); };
  f();
  return ExitCode.Success;
}"#,
    );
    let built = compile(&files, BuildMode::Program, Stop::AfterLower);
    if let Some(program) = built.core {
        panic!(
            "[capabilities.with.region]\n{}",
            tero_core::print_program(&program)
        );
    }
    assert_eq!(built.diagnostics.len(), 1, "{:?}", built.diagnostics);
    let d = &built.diagnostics[0];
    assert!(
        d.rule_id().is_some_and(|rule| matches!(
            rule.as_str(),
            "capabilities.with.region"
                | "expressions.function.effects"
                | "capabilities.lambda.escape"
                | "capabilities.lambda.escape_check"
                | "memory.scope.captured"
        )) || d
            .labels
            .iter()
            .any(|l| l.message.contains("[capabilities.with.region]")),
        "{d:?}"
    );
}
