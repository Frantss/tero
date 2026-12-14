mod support;

use support::*;
use tero_core::{ArgMode, BlockEnd, Callee, Expr, Function, Stmt};
use tero_types::Projection;

fn copies(program: &tero_core::Program) -> Vec<&Function> {
    program
        .functions
        .iter()
        .filter(|f| f.instance.source == "$copy")
        .collect()
}

fn tail_calls(function: &Function) -> Vec<(Vec<ArgMode>, Vec<tero_core::Operand>)> {
    fn walk(block: &tero_core::Block, found: &mut Vec<(Vec<ArgMode>, Vec<tero_core::Operand>)>) {
        for statement in &block.statements {
            let (Stmt::Let { value, .. } | Stmt::Do { value, .. }) = statement;
            nested(value, found);
        }
        match &block.end {
            BlockEnd::TailCall(tail) => {
                found.push((tail.arg_modes.clone(), tail.call.args.clone()))
            }
            BlockEnd::Yield(expr) => nested(expr, found),
            _ => {}
        }
    }
    fn nested(expr: &Expr, found: &mut Vec<(Vec<ArgMode>, Vec<tero_core::Operand>)>) {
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

fn bool_switch() -> Decision {
    switch(
        place(0, vec![]),
        vec![
            (Constructor::Bool(true), arm(0)),
            (Constructor::Bool(false), arm(1)),
        ],
        None,
    )
}

fn copy_called_before_tail_call(program: &tero_core::Program, function: &Function) -> bool {
    let text = tero_core::print_program(program);
    let copy_id = program
        .functions
        .iter()
        .position(|f| f.instance.source == "$copy")
        .expect("a copy function");
    let _ = function;
    text.contains(&format!("= call f{copy_id}("))
}

#[test]
fn a_join_of_a_fresh_and_a_borrowed_value_is_copied_before_the_tail_call() {
    let mut f = fixture(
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
    plan(&mut f, 0, &[("Bool", &[])], 2, bool_switch());
    plan(&mut f, 1, &[("Bool", &[])], 2, bool_switch());
    let program = lower_fixture(&f);
    snapshot("soundness_join", &program);
    let pick = program.functions.iter().find(|f| f.name == "pick").unwrap();
    assert_eq!(copies(&program).len(), 1);
    assert!(copy_called_before_tail_call(&program, pick));
    let calls = tail_calls(pick);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0[0], ArgMode::Fresh);
    assert_eq!(calls[0].0[1], ArgMode::Borrowed);
}

#[test]
fn an_owned_local_passed_twice_is_copied_for_one_argument() {
    let mut f = fixture(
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
    plan(&mut f, 0, &[("Bool", &[])], 2, bool_switch());
    let program = lower_fixture(&f);
    snapshot("soundness_owned_twice", &program);
    let twice = program
        .functions
        .iter()
        .find(|f| f.name == "twice")
        .unwrap();
    assert_eq!(copies(&program).len(), 1);
    let calls = tail_calls(twice);
    assert_eq!(calls[0].0[0], ArgMode::Fresh);
    assert_eq!(calls[0].0[1], ArgMode::Reuses(tero_core::LocalId(0)));
}

#[test]
fn a_view_of_a_value_built_here_is_copied_before_the_tail_call() {
    let mut f = fixture(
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
    for site in 0..2 {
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
        let _ = (first, rest);
        let _ = site;
    }
    let build_plan = |f: &Fixture, first_name: &str| {
        let first = Binding {
            local: f
                .resolved
                .locals
                .iter()
                .filter(|l| l.name == first_name)
                .nth(0)
                .unwrap()
                .id,
            place: place(0, vec![Projection::ArrayItem(0)]),
        };
        let rest = Binding {
            local: f
                .resolved
                .locals
                .iter()
                .filter(|l| l.name == "rest")
                .nth(0)
                .unwrap()
                .id,
            place: place(
                0,
                vec![Projection::ArrayRest {
                    skip_front: 1,
                    skip_back: 0,
                }],
            ),
        };
        (first, rest)
    };
    let (first, rest) = build_plan(&f, "first");
    let array_int = {
        let int = f.ty_of("Int", &[]);
        f.ty_of("Array", &[int])
    };
    let tree = |bindings: Vec<Binding>| {
        switch(
            place(0, vec![]),
            vec![
                (
                    Constructor::ArrayLength {
                        length: 1,
                        or_more: true,
                    },
                    arm_with(0, bindings),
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
        )
    };
    f.set_plan(
        0,
        DecisionPlan {
            scrutinees: vec![array_int],
            arms: 2,
            templates: vec![],
            tree: tree(vec![first, rest]),
        },
    );
    let locals: Vec<_> = f
        .resolved
        .locals
        .iter()
        .filter(|l| l.name == "first" || l.name == "rest")
        .map(|l| (l.name.clone(), l.id))
        .collect();
    let first2 = locals
        .iter()
        .filter(|(n, _)| n == "first")
        .nth(1)
        .unwrap()
        .1;
    let rest2 = locals.iter().filter(|(n, _)| n == "rest").nth(1).unwrap().1;
    f.set_plan(
        1,
        DecisionPlan {
            scrutinees: vec![array_int],
            arms: 2,
            templates: vec![],
            tree: tree(vec![
                Binding {
                    local: first2,
                    place: place(0, vec![Projection::ArrayItem(0)]),
                },
                Binding {
                    local: rest2,
                    place: place(
                        0,
                        vec![Projection::ArrayRest {
                            skip_front: 1,
                            skip_back: 0,
                        }],
                    ),
                },
            ]),
        },
    );
    let program = lower_fixture(&f);
    snapshot("soundness_live_view", &program);
    let start = program
        .functions
        .iter()
        .find(|f| f.name == "start")
        .unwrap();
    assert_eq!(copies(&program).len(), 1);
    let calls = tail_calls(start);
    assert_eq!(calls[0].0[0], ArgMode::Fresh);
    assert!(matches!(&calls[0].1[0], tero_core::Operand::Local { .. }));
    let _ = Callee::Function(tero_core::FunctionId(0));
}

#[test]
fn a_borrowed_argument_for_a_parameter_that_other_calls_own_is_copied() {
    let mut f = fixture(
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
    plan(&mut f, 0, &[("Bool", &[])], 2, bool_switch());
    plan(&mut f, 1, &[("Bool", &[])], 2, bool_switch());
    let program = lower_fixture(&f);
    snapshot("soundness_mixed_flow", &program);
    let mixed = program
        .functions
        .iter()
        .find(|f| f.name == "mixed")
        .unwrap();
    assert_eq!(copies(&program).len(), 1);
    let modes: Vec<Vec<ArgMode>> = tail_calls(mixed).into_iter().map(|(m, _)| m).collect();
    assert!(modes.contains(&vec![ArgMode::Fresh, ArgMode::Borrowed, ArgMode::Scalar]));
}

#[test]
fn a_function_value_that_captures_a_local_keeps_it_from_being_consumed() {
    let mut f = fixture(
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
    plan(&mut f, 0, &[("Bool", &[])], 2, bool_switch());
    let program = lower_fixture(&f);
    snapshot("soundness_closure_capture", &program);
    let text = tero_core::print_program(&program);
    assert!(
        text.contains("grow append Array<Int> base l0 args [l1] consumes false"),
        "{text}"
    );
}
