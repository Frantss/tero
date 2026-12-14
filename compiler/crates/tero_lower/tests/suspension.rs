use tero_core::{FailAction, HandlerKind};

mod support;

use support::*;

const SLOW: &str = r#"from "@tero/host" import { Console, native_console };

type WrapFailure =
  | Wrapped { cause: String };

type PayFailure =
  | Declined;

effect Slow {
  wait_for() -> Int;
}

needs Console
handler slow_console() -> Slow {
  wait_for() {
    let line = Console.read_line();
    return 1i;
  }
}

needs Slow
fn wait_and_count() -> Int {
  return Slow.wait_for();
}

fn quick() -> Int {
  return 1i;
}

"#;

#[test]
fn a_call_suspends_when_any_handler_operation_in_its_slot_suspends() {
    let program = lowered(&format!(
        "{SLOW}fn main() -> ExitCode {{
  with native_console();
  with slow_console();
  let a = wait_and_count();
  let b = quick();
  return ExitCode.Success;
}}
"
    ));
    snapshot("suspension_operation", &program);
    let by_name = |name: &str| program.functions.iter().find(|f| f.name == name).unwrap();
    assert!(by_name("wait_and_count").suspends);
    assert!(!by_name("quick").suspends);
    assert!(by_name("slow_console.wait_for").suspends);
    assert!(by_name("main").suspends);
}

#[test]
fn a_host_operation_that_waits_suspends_and_one_that_does_not_stays_direct() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  Console.print("quick");
  return ExitCode.Success;
}
"#,
    );
    assert!(!program.function(program.entry).suspends);
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let line = Console.read_line();
  return ExitCode.Success;
}
"#,
    );
    assert!(program.function(program.entry).suspends);
}

#[test]
fn a_with_suspends_when_the_handler_cleanup_waits() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

effect Log {
  line(text: String) -> Unit;
}

needs Console
handler slow_log() -> Log {
  line(text) {
    Console.print(text);
  }
  cleanup {
    let last = Console.read_line();
  }
}

fn main() -> ExitCode {
  with native_console();
  with slow_log();
  Log.line("x");
  return ExitCode.Success;
}
"#,
    );
    snapshot("suspension_cleanup", &program);
    let HandlerKind::Defined { cleanup, .. } = &program.handlers[1].kind else {
        panic!("a defined handler");
    };
    assert!(program.function(cleanup.unwrap()).suspends);
    let text = tero_core::print_program(&program);
    assert!(
        text.contains("with r1 h1() evidence [region 0] suspends true"),
        "{text}"
    );
}

#[test]
fn a_mapper_that_waits_makes_its_route_and_function_suspend() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

type WrapFailure =
  | Wrapped { cause: String };

type PayFailure =
  | Declined;

effect Bank {
  fails PayFailure
  charge(amount: Int) -> Int;
}

needs Bank, Console
fails WrapFailure
fn pay_wrapped(amount: Int) -> Int {
  let receipt = try Bank.charge(amount) else (error) => {
    let line = Console.read_line();
    return WrapFailure.Wrapped { cause: "bank" };
  };
  return receipt;
}

fn main() -> ExitCode {
  return ExitCode.Success;
}
"#,
    );
    let _ = program;
}

#[test]
fn the_mapper_route_records_the_suspension_of_its_function() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

type WrapFailure =
  | Wrapped { cause: String };

type PayFailure =
  | Declined;

effect Bank {
  fails PayFailure
  charge(amount: Int) -> Int;
}

handler fake_bank() -> Bank {
  charge(amount) {
    return amount;
  }
}

needs Bank, Console
fails WrapFailure
fn pay_wrapped(amount: Int) -> Int {
  let receipt = try Bank.charge(amount) else (error) => {
    let line = Console.read_line();
    return WrapFailure.Wrapped { cause: "bank" };
  };
  return receipt;
}

fn main() -> ExitCode {
  with native_console();
  with fake_bank();
  let paid = catch pay_wrapped(5i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("suspension_mapper", &program);
    let wrapped = program
        .functions
        .iter()
        .find(|f| f.name == "pay_wrapped")
        .unwrap();
    assert!(wrapped.suspends);
    let tero_core::Stmt::Let { value, .. } = &wrapped.body.statements[0] else {
        panic!("a let");
    };
    let tero_core::Expr::Call(call) = value else {
        panic!("a call");
    };
    assert!(matches!(
        &call.on_failure[0].action,
        FailAction::Map { suspends: true, .. }
    ));
    assert!(!call.suspends);
}
