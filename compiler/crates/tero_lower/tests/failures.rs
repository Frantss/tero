use tero_core::{ArgMode, BlockEnd, Expr, FailAction, FailExit};

mod support;

use support::*;

const BANK: &str = r#"type PayFailure =
  | Declined
  | Unreachable { host: String };

type WrapFailure =
  | Wrapped { cause: String };

effect Bank {
  fails PayFailure
  charge(amount: Int) -> Int;
}

handler fake_bank() -> Bank {
  charge(amount) {
    return amount;
  }
}

needs Bank
fails PayFailure
fn pay(amount: Int) -> Int {
  let receipt = try Bank.charge(amount);
  return receipt;
}

"#;

fn bank(rest: &str) -> tero_core::Program {
    lowered(&format!("{BANK}{rest}"))
}

#[test]
fn a_try_call_ends_the_function_with_the_failure() {
    let program = bank(
        r#"fn main() -> ExitCode {
  with fake_bank();
  let paid = catch pay(5i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("failure_try_and_catch_call", &program);
    let pay = program.functions.iter().find(|f| f.name == "pay").unwrap();
    assert_eq!(pay.fails.len(), 1);
    let text = tero_core::print_program(&program);
    assert!(
        text.contains("on_failure [PayFailure => function]"),
        "{text}"
    );
    assert!(
        text.contains("on_failure [PayFailure => catch r1]"),
        "{text}"
    );
}

#[test]
fn try_else_maps_the_failure_before_passing_it_on() {
    let program = bank(
        r#"needs Bank
fails WrapFailure
fn pay_wrapped(amount: Int) -> Int {
  let receipt = try Bank.charge(amount) else (error) => WrapFailure.Wrapped { cause: "bank" };
  return receipt;
}

fn main() -> ExitCode {
  with fake_bank();
  let paid = catch pay_wrapped(5i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("failure_try_else", &program);
    let text = tero_core::print_program(&program);
    assert!(text.contains("map f"), "{text}");
}

#[test]
fn a_tail_call_marked_try_else_stays_a_tail_call_with_a_mapper_route() {
    let program = bank(
        r#"needs Bank
fails WrapFailure
fn pay_tail(amount: Int) -> Int {
  return try pay(amount) else (error) => WrapFailure.Wrapped { cause: "bank" };
}

fn main() -> ExitCode {
  with fake_bank();
  let paid = catch pay_tail(5i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("failure_tail_try_else", &program);
    let tail = program
        .functions
        .iter()
        .find(|f| f.name == "pay_tail")
        .unwrap();
    let BlockEnd::TailCall(call) = &tail.body.end else {
        panic!("a tail call: {:?}", tail.body.end);
    };
    assert!(matches!(
        call.call.on_failure[0].action,
        FailAction::Map {
            exit: FailExit::Function,
            ..
        }
    ));
    assert_eq!(call.arg_modes, vec![ArgMode::Scalar]);
}

#[test]
fn a_try_call_in_tail_position_is_a_tail_call() {
    let program = bank(
        r#"needs Bank
fails PayFailure
fn pay_again(amount: Int) -> Int {
  return try pay(amount);
}

fn main() -> ExitCode {
  with fake_bank();
  let paid = catch pay_again(5i);
  return ExitCode.Success;
}
"#,
    );
    let again = program
        .functions
        .iter()
        .find(|f| f.name == "pay_again")
        .unwrap();
    assert!(matches!(again.body.end, BlockEnd::TailCall(_)));
}

#[test]
fn catch_in_three_forms_makes_a_catch_region() {
    let program = bank(
        r#"needs Bank
fails WrapFailure, PayFailure
fn both(amount: Int) -> Int {
  let receipt = try Bank.charge(amount);
  fail WrapFailure.Wrapped { cause: "stop" };
}

needs Bank
fails WrapFailure
fn partial(amount: Int) -> Result<Int, PayFailure> {
  return try catch<PayFailure> both(amount);
}

needs Bank
fn block_form(amount: Int) -> Result<Int, PayFailure> {
  return catch {
    let first = try pay(amount);
    let second = try pay(first);
    return first + second;
  };
}

fn main() -> ExitCode {
  with fake_bank();
  let a = catch<PayFailure> pay(1i);
  let b = catch partial(2i);
  let c = block_form(3i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("failure_catch_forms", &program);
    let text = tero_core::print_program(&program);
    assert!(text.contains("catch r"), "{text}");
    let both = program.functions.iter().find(|f| f.name == "both").unwrap();
    assert!(both.fails.len() == 2);
    let _ = Expr::Operand;
}

#[test]
fn a_failing_handler_setup_routes_its_failure_like_a_try() {
    let program = lowered(
        r#"type PayFailure =
  | Declined;

effect Bank {
  charge(amount: Int) -> Int;
}

effect Vault {
  fails PayFailure
  open() -> Int;
}

handler fake_vault() -> Vault {
  open() {
    return 7i;
  }
}

needs Vault
fails PayFailure
handler vault_bank() -> Bank {
  let code = try Vault.open();
  charge(amount) {
    return code + amount;
  }
}

needs Bank
fn pay(amount: Int) -> Int {
  return Bank.charge(amount);
}

fn main() -> ExitCode {
  with fake_vault();
  let result = catch {
    with try vault_bank();
    let paid = pay(5i);
    return paid;
  };
  return ExitCode.Success;
}
"#,
    );
    snapshot("failure_handler_setup", &program);
    let text = tero_core::print_program(&program);
    assert!(text.contains("on_failure [PayFailure => catch r"), "{text}");
}

#[test]
fn a_tail_call_translates_the_callees_failure_index() {
    use tero_base::BuildMode;
    use tero_driver::{Stop, compile};
    let mut files = read_program("hello");
    files.insert(
        "app/main.tero",
        "type A = | First;
type B = | Second;
fails B
fn inner() -> Int { fail B.Second; }
fails A, B
fn outer(flag: Bool) -> Int {
  return match flag {
    true => { fail A.First; },
    false => try inner(),
  };
}
fn main() -> ExitCode {
  let _ = catch outer(false);
  return ExitCode.Success;
}",
    );
    let built = compile(&files, BuildMode::Program, Stop::AfterLower);
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let mut program = built.core.unwrap();
    let text = tero_core::print_program(&program);
    let outer = program
        .functions
        .iter_mut()
        .find(|f| f.name == "outer")
        .unwrap();
    let BlockEnd::Yield(value) = &mut outer.body.end else {
        panic!("{text}")
    };
    let Expr::Switch(s) = value.as_mut() else {
        panic!("{text}")
    };
    let BlockEnd::TailCall(tail) = &mut s.default.as_mut().unwrap().end else {
        panic!("{text}")
    };
    let route = &mut tail.call.on_failure[0];
    assert_eq!(route.failure, outer.fails[1], "{text}");
    let FailAction::Map { mapper, mapped, .. } = route.action else {
        panic!("[failures.try.passes_on]\n{text}");
    };
    assert_eq!(mapped, route.failure);
    route.action = FailAction::Exit(FailExit::Function);
    let forward = program.function(mapper);
    assert!(
        matches!(&forward.body.end, BlockEnd::Yield(expr) if matches!(expr.as_ref(), Expr::Operand(tero_core::Operand::Local { local, .. }) if *local == forward.params[0]))
    );
    assert!(
        tero_core::validate(&program)
            .unwrap_err()
            .contains("failure index")
    );
}
