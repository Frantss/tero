use tero_core::{ArgMode, BlockEnd, Expr, FunctionKind, Ownership};

mod support;

use support::*;

fn tail_modes(function: &tero_core::Function) -> Vec<Vec<ArgMode>> {
    fn walk(block: &tero_core::Block, found: &mut Vec<Vec<ArgMode>>) {
        for statement in &block.statements {
            let (tero_core::Stmt::Let { value, .. } | tero_core::Stmt::Do { value, .. }) =
                statement;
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

#[test]
fn an_accumulator_loop_that_appends_to_an_array_reuses_the_accumulator() {
    let f = fixture(
        "fn build(acc: Array<Int>, i: Int, n: Int) -> Array<Int> {
  return match i >= n {
    true => acc,
    false => build([...acc, i], i + 1i, n),
  };
}

fn main() -> ExitCode {
  let items = build([], 0i, 5i);
  return ExitCode.Success;
}
",
    );
    let program = lower_fixture(&f);
    snapshot("tail_array_append_loop", &program);
    let build = &program.functions[1];
    assert_eq!(build.tail_group, Some(0));
    assert_eq!(build.locals[0].ownership, Ownership::Owned);
    assert_eq!(
        tail_modes(build),
        vec![vec![
            ArgMode::Reuses(tero_core::LocalId(0)),
            ArgMode::Scalar,
            ArgMode::Scalar
        ]]
    );
}

#[test]
fn a_record_fold_over_a_borrowed_array_borrows_the_slice_and_reuses_the_record() {
    let f = fixture(
        r#"type Total = {
  sum: Int,
  seen: Int,
};

fn fold(items: Array<Int>, total: Total) -> Total {
  return match items {
    [first, ...rest] => fold(rest, Total { sum: total.sum + first, ...total }),
    [] => total,
  };
}

fn main() -> ExitCode {
  let result = fold([1i, 2i, 3i], Total { sum: 0i, seen: 0i });
  return ExitCode.Failure { code: result.sum };
}
"#,
    );
    let program = lower_fixture(&f);
    snapshot("tail_record_fold", &program);
    let fold = &program.functions[1];
    assert_eq!(fold.locals[0].ownership, Ownership::Borrowed);
    assert_eq!(fold.locals[1].ownership, Ownership::Owned);
    assert_eq!(
        tail_modes(fold),
        vec![vec![
            ArgMode::Borrowed,
            ArgMode::Reuses(tero_core::LocalId(1))
        ]]
    );
}

#[test]
fn a_report_built_line_by_line_appends_each_line_in_place() {
    let program = lowered(
        r#"fn report(text: String, line: Int, last: Int) -> String {
  return match line > last {
    true => text,
    false => report("{text}line {line}: ok\n", line + 1i, last),
  };
}

fn main() -> ExitCode {
  let text = report("", 1i, 3i);
  return ExitCode.Success;
}
"#,
    );
    snapshot("tail_string_report", &program);
    let printed = tero_core::print_program(&program);
    assert!(printed.contains("consumes true"), "{printed}");
    assert!(
        printed.contains("modes [reuses l0, scalar, scalar]"),
        "{printed}"
    );
}

#[test]
fn a_string_build_over_an_owned_accumulator_appends_to_it_in_place() {
    let f = fixture(
        r#"fn build(acc: String, i: Int, n: Int) -> String {
  return match i >= n {
    true => acc,
    false => build("{acc}{i}", i + 1i, n),
  };
}

fn main() -> ExitCode {
  let text = build("", 0i, 5i);
  return ExitCode.Success;
}
"#,
    );
    let program = lower_fixture(&f);
    snapshot("tail_string_build", &program);
    let build = &program.functions[1];
    assert_eq!(build.locals[0].ownership, Ownership::Owned);
    assert_eq!(
        tail_modes(build),
        vec![vec![
            ArgMode::Reuses(tero_core::LocalId(0)),
            ArgMode::Scalar,
            ArgMode::Scalar
        ]]
    );
    assert!(
        tero_core::print_program(&program)
            .contains("grow concat String base l0! args [l6!] consumes true")
    );
}

#[test]
fn mutual_tail_recursion_shares_one_group_and_owns_the_accumulator() {
    let f = fixture(
        r#"type Total = {
  sum: Int,
  seen: Int,
};

fn ping(total: Total, n: Int) -> Total {
  return match n <= 0i {
    true => total,
    false => pong(Total { sum: total.sum + n, ...total }, n - 1i),
  };
}

fn pong(total: Total, n: Int) -> Total {
  return match n <= 0i {
    true => total,
    false => ping(Total { seen: total.seen + 1i, ...total }, n - 1i),
  };
}

fn main() -> ExitCode {
  let result = ping(Total { sum: 0i, seen: 0i }, 6i);
  return ExitCode.Failure { code: result.sum };
}
"#,
    );
    let program = lower_fixture(&f);
    snapshot("tail_mutual_recursion", &program);
    let (ping, pong) = (&program.functions[1], &program.functions[2]);
    assert_eq!(ping.tail_group, pong.tail_group);
    assert!(ping.tail_group.is_some());
    assert_eq!(ping.locals[0].ownership, Ownership::Owned);
    assert_eq!(pong.locals[0].ownership, Ownership::Owned);
    assert_eq!(
        tail_modes(ping),
        vec![vec![
            ArgMode::Reuses(tero_core::LocalId(0)),
            ArgMode::Scalar
        ]]
    );
    assert_eq!(
        tail_modes(pong),
        vec![vec![
            ArgMode::Reuses(tero_core::LocalId(0)),
            ArgMode::Scalar
        ]]
    );
}

#[test]
fn a_dead_temporary_between_the_accumulator_and_the_piece_keeps_the_reuse() {
    let f = fixture(
        "fn build(acc: Array<Int>, i: Int, n: Int) -> Array<Int> {
  let scratch = [i, i, i];
  return match i >= n {
    true => acc,
    false => build(Array.append(acc, i), i + 1i, n),
  };
}

fn main() -> ExitCode {
  let items = build([], 0i, 5i);
  return ExitCode.Success;
}
",
    );
    let program = lower_fixture(&f);
    snapshot("tail_dead_temporary", &program);
    let build = &program.functions[1];
    assert_eq!(
        tail_modes(build),
        vec![vec![
            ArgMode::Reuses(tero_core::LocalId(0)),
            ArgMode::Scalar,
            ArgMode::Scalar
        ]]
    );
    assert!(matches!(build.kind, FunctionKind::Declared));
}

#[test]
fn a_read_that_ends_in_a_scalar_before_the_grow_does_not_keep_the_base_alive() {
    let program = lowered(
        r#"fn build(built: Array<Int>, rest: Array<Int>) -> Array<Int> {
  return match rest {
    [first, ...more] => build(Array.append(built, first + Array.length(built)), more),
    [] => built,
  };
}

fn main() -> ExitCode {
  let out = build([], [4i, 5i, 6i]);
  return ExitCode.Failure { code: Array.length(out) };
}
"#,
    );
    snapshot("tail_scalar_read_before_grow", &program);
    let printed = tero_core::print_program(&program);
    assert!(printed.contains("consumes true"), "{printed}");
    assert!(!printed.contains("consumes false"), "{printed}");
    assert!(printed.contains("modes [reuses l0, borrowed]"), "{printed}");
}

#[test]
fn a_loop_entered_with_a_call_result_still_copies_the_slice_it_walks() {
    let program = lowered(
        r#"fn source() -> Array<Int> {
  return [1i, 2i, 3i];
}

fn keep(items: Array<Int>, kept: Array<Int>) -> Array<Int> {
  return match items {
    [first, ...rest] => keep(rest, Array.append(kept, first)),
    [] => kept,
  };
}

fn start() -> Array<Int> {
  return keep(source(), Array.empty<Int>());
}

fn main() -> ExitCode {
  let out = start();
  return ExitCode.Failure { code: Array.length(out) };
}
"#,
    );
    snapshot("tail_entered_with_a_call_result", &program);
    let printed = tero_core::print_program(&program);
    assert!(
        printed.contains("local l0 items: Array<Int> owned"),
        "{printed}"
    );
    assert!(printed.contains(" _copy: Array<Int>"), "{printed}");
}
