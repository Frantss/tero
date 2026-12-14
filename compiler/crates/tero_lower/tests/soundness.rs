mod support;

use support::*;
use tero_core::{ArgMode, BlockEnd, Expr, Function, Stmt};

fn copies(program: &tero_core::Program) -> Vec<&Function> {
    program
        .functions
        .iter()
        .filter(|f| f.instance.source == "$copy")
        .collect()
}

fn tail_modes(function: &Function) -> Vec<Vec<ArgMode>> {
    fn walk(block: &tero_core::Block, found: &mut Vec<Vec<ArgMode>>) {
        for statement in &block.statements {
            let (Stmt::Let { value, .. } | Stmt::Do { value, .. }) = statement;
            nested(value, found);
        }
        match &block.end {
            BlockEnd::TailCall(tail) => found.push(tail.arg_modes.clone()),
            BlockEnd::Yield(expr) => nested(expr, found),
            _ => {}
        }
    }
    fn nested(expr: &Expr, found: &mut Vec<Vec<ArgMode>>) {
        match expr {
            Expr::Switch(switch) => {
                for case in &switch.cases {
                    walk(&case.body, found);
                }
                if let Some(default) = &switch.default {
                    walk(default, found);
                }
            }
            Expr::If {
                then, otherwise, ..
            } => {
                walk(then, found);
                walk(otherwise, found);
            }
            Expr::Block(block) => walk(block, found),
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(&function.body, &mut found);
    found
}

fn find<'p>(program: &'p tero_core::Program, name: &str) -> &'p Function {
    program.functions.iter().find(|f| f.name == name).unwrap()
}

#[test]
fn a_join_of_a_fresh_and_a_borrowed_value_is_copied_before_the_tail_call() {
    let program = lowered(
        r#"fn pick(acc: Array<Int>, other: Array<Int>, flag: Bool, i: Int, n: Int) -> Array<Int> {
  let next = match flag {
    true => Array.append(acc, i),
    false => other,
  };
  return match i >= n {
    true => next,
    false => pick(next, other, flag, i + 1i, n),
  };
}

fn main() -> ExitCode {
  let items = pick([], [], true, 0i, 3i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("soundness_join", &program);
    assert_eq!(copies(&program).len(), 1);
    assert_eq!(
        tail_modes(find(&program, "pick")),
        vec![vec![
            ArgMode::Fresh,
            ArgMode::Borrowed,
            ArgMode::Scalar,
            ArgMode::Scalar,
            ArgMode::Scalar
        ]]
    );
}

#[test]
fn an_owned_local_passed_twice_is_copied_for_one_argument() {
    let program = lowered(
        r#"fn twice(first: Array<Int>, second: Array<Int>, i: Int) -> Array<Int> {
  return match i >= 3i {
    true => first,
    false => {
      let built = Array.append(first, i);
      return twice(built, built, i + 1i);
    },
  };
}

fn main() -> ExitCode {
  let items = twice([], [], 0i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("soundness_owned_twice", &program);
    assert_eq!(copies(&program).len(), 1);
    let modes = tail_modes(find(&program, "twice"));
    assert_eq!(modes[0][0], ArgMode::Fresh);
    assert_eq!(modes[0][1], ArgMode::Reuses(tero_core::LocalId(0)));
}

#[test]
fn a_view_of_a_value_built_here_is_copied_before_the_tail_call() {
    let program = lowered(
        r#"fn drain(items: Array<Int>, total: Int) -> Int {
  return match items {
    [first, ...rest] => drain(rest, total + first),
    [] => total,
  };
}

fn start(n: Int) -> Int {
  let built = [n, n];
  return match built {
    [first, ...rest] => drain(rest, first),
    [] => 0i,
  };
}

fn main() -> ExitCode {
  let total = start(2i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("soundness_live_view", &program);
    assert_eq!(copies(&program).len(), 1);
    assert_eq!(tail_modes(find(&program, "start"))[0][0], ArgMode::Fresh);
}

#[test]
fn a_borrowed_argument_for_a_parameter_that_other_calls_own_is_copied() {
    let program = lowered(
        r#"fn mixed(acc: Array<Int>, fixed: Array<Int>, i: Int) -> Array<Int> {
  return match i >= 3i {
    true => acc,
    false => match i >= 1i {
      true => mixed(fixed, fixed, i + 1i),
      false => mixed(Array.append(acc, i), fixed, i + 1i),
    },
  };
}

fn main() -> ExitCode {
  let items = mixed([], [], 0i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("soundness_mixed_flow", &program);
    assert_eq!(copies(&program).len(), 1);
    let modes = tail_modes(find(&program, "mixed"));
    assert!(modes.contains(&vec![ArgMode::Fresh, ArgMode::Borrowed, ArgMode::Scalar]));
}

#[test]
fn a_function_value_that_captures_a_local_keeps_it_from_being_consumed() {
    let program = lowered(
        r#"fn build(acc: Array<Int>, i: Int) -> Array<Int> {
  let measure = (x) => Array.length(acc) + x;
  let next = Array.append(acc, i);
  let later = measure(1i);
  return match i >= 3i {
    true => next,
    false => build(next, i + later),
  };
}

fn main() -> ExitCode {
  let items = build([], 0i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("soundness_closure_capture", &program);
    let text = tero_core::print_program(&program);
    assert!(
        text.contains("grow append Array<Int> base l0 args [l1] consumes false"),
        "{text}"
    );
}
