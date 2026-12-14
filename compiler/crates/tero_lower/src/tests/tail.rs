use tero_core::{ArgMode, BlockEnd, Expr, FunctionKind, Ownership};
use tero_types::{Constructor, Projection};

use super::*;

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

fn bool_switch(on_true: u32, on_false: u32) -> Decision {
    switch(
        place(0, vec![]),
        vec![
            (Constructor::Bool(true), arm(on_true)),
            (Constructor::Bool(false), arm(on_false)),
        ],
        None,
    )
}

#[test]
fn an_accumulator_loop_that_appends_to_an_array_reuses_the_accumulator() {
    let mut f = fixture_with_array(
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
    plan(&mut f, 0, &[("Bool", &[])], 2, bool_switch(0, 1));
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
    let mut f = fixture(
        r#"type Total = {
  sum: Int,
  seen: Int,
};

fn fold(items: Array<Int>, total: Total) -> Total {
  return match items {
    [first, ...rest] => fold(rest, Total { ...total, sum: total.sum + first }),
    [] => total,
  };
}

fn main() -> ExitCode {
  let result = fold([1i, 2i, 3i], Total { sum: 0i, seen: 0i });
  return ExitCode.Failure { code: result.sum };
}
"#,
    );
    let first = bind(&f, "first", place(0, vec![Projection::ArrayItem(0)]));
    let rest = bind(
        &f,
        "rest",
        place(
            0,
            vec![Projection::ArrayRest {
                skip_front: 1,
                skip_back: 0,
            }],
        ),
    );
    plan(
        &mut f,
        0,
        &[("Array", &["Int"])],
        2,
        switch(
            place(0, vec![]),
            vec![
                (
                    Constructor::ArrayLength {
                        length: 1,
                        or_more: true,
                    },
                    arm_with(0, vec![first, rest]),
                ),
                (
                    Constructor::ArrayLength {
                        length: 0,
                        or_more: false,
                    },
                    arm(1),
                ),
            ],
            None,
        ),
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
fn a_string_build_passes_the_interpolated_string_as_fresh() {
    let mut f = fixture(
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
    plan(&mut f, 0, &[("Bool", &[])], 2, bool_switch(0, 1));
    let program = lower_fixture(&f);
    snapshot("tail_string_build", &program);
    let build = &program.functions[1];
    assert_eq!(build.locals[0].ownership, Ownership::Owned);
    assert_eq!(
        tail_modes(build),
        vec![vec![ArgMode::Fresh, ArgMode::Scalar, ArgMode::Scalar]]
    );
}

#[test]
fn mutual_tail_recursion_shares_one_group_and_owns_the_accumulator() {
    let mut f = fixture(
        r#"type Total = {
  sum: Int,
  seen: Int,
};

fn ping(total: Total, n: Int) -> Total {
  return match n <= 0i {
    true => total,
    false => pong(Total { ...total, sum: total.sum + n }, n - 1i),
  };
}

fn pong(total: Total, n: Int) -> Total {
  return match n <= 0i {
    true => total,
    false => ping(Total { ...total, seen: total.seen + 1i }, n - 1i),
  };
}

fn main() -> ExitCode {
  let result = ping(Total { sum: 0i, seen: 0i }, 6i);
  return ExitCode.Failure { code: result.sum };
}
"#,
    );
    plan(&mut f, 0, &[("Bool", &[])], 2, bool_switch(0, 1));
    plan(&mut f, 1, &[("Bool", &[])], 2, bool_switch(0, 1));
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
    let mut f = fixture_with_array(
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
    plan(&mut f, 0, &[("Bool", &[])], 2, bool_switch(0, 1));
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
