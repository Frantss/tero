use tero_types::Constructor;
use tero_types::Projection;

mod support;

use support::*;

#[test]
fn a_function_value_captures_what_it_uses_and_is_called_through_its_closure() {
    let program = lowered(
        r#"fn apply(change: (Int) => Int, value: Int) -> Int {
  return change(value);
}

fn main() -> ExitCode {
  let offset = 10i;
  let label = "x";
  let result = apply((n) => n + offset, 5i);
  return ExitCode.Failure { code: result };
}
"#,
    );
    snapshot("closure_capture", &program);
    let closure = program
        .functions
        .iter()
        .find(|f| f.kind == tero_core::FunctionKind::FunctionValue)
        .expect("a function value");
    assert!(closure.captures.is_empty(), "a literal capture is inlined");
}

#[test]
fn a_function_value_captures_a_local_by_value() {
    let program = lowered(
        r#"fn apply(change: (Int) => Int, value: Int) -> Int {
  return change(value);
}

fn compute(offset: Int) -> Int {
  let doubled = offset * 2i;
  return apply((n) => n + doubled, 5i);
}

fn main() -> ExitCode {
  let result = compute(3i);
  return ExitCode.Failure { code: result };
}
"#,
    );
    snapshot("closure_capture_local", &program);
    let closure = program
        .functions
        .iter()
        .find(|f| f.kind == tero_core::FunctionKind::FunctionValue)
        .expect("a function value");
    assert_eq!(closure.captures.len(), 1);
}

#[test]
fn a_function_value_that_waits_gives_a_second_instance_of_the_callee() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

fn run(act: () => Option<String>) -> Option<String> {
  return act();
}

needs Console
fn main_work() -> Int {
  let line = run(() => Console.read_line());
  let none = run(() => Option.None);
  return 0i;
}

fn main() -> ExitCode {
  with native_console();
  let code = main_work();
  return ExitCode.Failure { code };
}
"#,
    );
    snapshot("closure_suspension_instances", &program);
    let runs: Vec<_> = program
        .functions
        .iter()
        .filter(|f| f.instance.source == "run")
        .collect();
    assert_eq!(runs.len(), 2);
    let bits: Vec<Vec<bool>> = runs
        .iter()
        .map(|f| f.instance.callback_suspends.clone())
        .collect();
    assert!(bits.contains(&vec![true]) && bits.contains(&vec![false]));
    for run in runs {
        assert_eq!(run.suspends, run.instance.callback_suspends[0]);
    }
    let work = program
        .functions
        .iter()
        .find(|f| f.name == "main_work")
        .unwrap();
    assert!(work.suspends);
    assert!(program.function(program.entry).suspends);
}

#[test]
fn a_library_style_map_through_reduce_lowers_with_instances_per_callback_and_type() {
    let mut f = fixture(
        r#"fn reduce<T, A>(items: Array<T>, initial: A, combine: (A, T) => A) -> A {
  return match items {
    [first, ...rest] => reduce(rest, combine(initial, first), combine),
    [] => initial,
  };
}

fn map<T, U>(items: Array<T>, change: (T) => U) -> Array<U> {
  return reduce(items, Array.empty<U>(), (mapped, item) => Array.append(mapped, change(item)));
}

fn main() -> ExitCode {
  let doubled = map([1i, 2i], (n) => n * 2i);
  let count = Array.length(doubled);
  return ExitCode.Failure { code: count };
}
"#,
    );
    let t = f.param_ty("reduce", 0);
    let array_of_t = f.ty_of("Array", &[t]);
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
    f.set_plan(
        0,
        tero_types::DecisionPlan {
            scrutinees: vec![array_of_t],
            arms: 2,
            templates: vec![],
            tree: switch(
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
        },
    );
    let program = lower_fixture(&f);
    snapshot("closure_library_map", &program);
    let reduce = program
        .functions
        .iter()
        .find(|f| f.instance.source == "reduce")
        .unwrap();
    assert!(reduce.tail_group.is_some());
}

#[test]
fn a_function_value_inside_a_function_value_captures_through_both() {
    let program = lowered(
        r#"fn apply(change: (Int) => Int, value: Int) -> Int {
  return change(value);
}

fn main() -> ExitCode {
  let base = apply((n) => n, 5i) + 1i;
  let result = apply((n) => {
    let inner = (m) => m + base + n;
    return inner(2i);
  }, 3i);
  return ExitCode.Failure { code: result };
}
"#,
    );
    snapshot("closure_nested", &program);
    let closures: Vec<_> = program
        .functions
        .iter()
        .filter(|f| f.kind == tero_core::FunctionKind::FunctionValue)
        .collect();
    assert_eq!(closures.len(), 3);
}
