#[path = "ownership/eval.rs"]
mod eval;
mod support;

use tero_base::BuildMode;
use tero_core::*;
use tero_driver::{Stop, compile};

fn project(source: &str) -> Program {
    let mut files = support::read_program("hello");
    files.insert("app/main.tero", source);
    let built = compile(&files, BuildMode::Program, Stop::AfterLower);
    assert!(
        built.diagnostics.is_empty(),
        "{:?}\n{source}",
        built.diagnostics
    );
    let program = built.core.unwrap();
    assert_ownership_predicates_agree(&program);
    program
}

const TYPES: &str = "type P = { x: Int, y: Int };
type W = { inner: P };
fn id(p: P) -> P { return p; }
fn make(p: P) -> () => Int { return () => p.x; }";

fn straight(before: &str, base: &str, after: &str) -> Program {
    project(&format!(
        "{TYPES}
fn main() -> ExitCode {{
  let a = P {{ x: 1i, y: 2i }};
  {before}
  let c = P {{ ...{base}, x: 10i }};
  return ExitCode.Failure {{ code: {after} + c.x }};
}}"
    ))
}

fn refuses_overwrite(mut program: Program, name: &str) {
    let text = print_program(&program);
    let function = program
        .functions
        .iter_mut()
        .find(|f| f.name == name)
        .unwrap();
    let (base, consumes) = function
        .body
        .statements
        .iter_mut()
        .find_map(|s| match s {
            Stmt::Let {
                value: Expr::RecordUpdate { base, consumes, .. },
                ..
            } => Some((base, consumes)),
            _ => None,
        })
        .unwrap();
    assert!(!*consumes, "[memory.reuse.in_place]\n{text}");
    let Operand::Local { local, last_use } = base else {
        panic!()
    };
    *last_use = true;
    *consumes = true;
    function.locals[local.0 as usize].ownership = Ownership::Owned;
    if let BlockEnd::TailCall(tail) = &mut function.body.end {
        tail.arg_modes[1] = ArgMode::Reuses(*local);
    }
    assert!(
        validate(&program).is_err(),
        "[memory.value.semantics]\n{text}"
    );
}

#[test]
fn record_keeps_its_field_alive() {
    refuses_overwrite(
        straight("let w = W { inner: a };", "a", "w.inner.x"),
        "main",
    );
}

#[test]
fn variant_keeps_its_payload_alive() {
    refuses_overwrite(
        straight(
            "let w = Option.Some { value: a };",
            "a",
            "match w { Option.Some { value } => value.x, Option.None => 0i }",
        ),
        "main",
    );
}

#[test]
fn ordinary_call_can_return_its_argument() {
    refuses_overwrite(straight("let b = id(a);", "b", "a.x"), "main");
}

#[test]
fn returned_closure_keeps_its_capture_alive() {
    refuses_overwrite(straight("let g = make(a);", "a", "g()"), "main");
}

#[test]
fn sibling_tail_argument_takes_its_own_copy_of_the_accumulator() {
    let p = project(&format!(
        "{TYPES}
fn step(w: W, acc: P, i: Int) -> Int {{
  let previous = w.inner.x;
  return step(W {{ inner: acc }}, P {{ ...acc, x: i }}, i + previous);
}}
fn main() -> ExitCode {{
  let a = P {{ x: 1i, y: 2i }};
  return ExitCode.Failure {{ code: step(W {{ inner: a }}, a, 1i) }};
}}"
    ));
    let text = print_program(&p);
    assert!(
        text.contains("record W (l8!)") && text.contains("base l1! set [0: l2] consumes true"),
        "[memory.reuse.in_place]\n{text}"
    );
}

#[test]
fn sibling_tail_argument_keeps_accumulator_alive() {
    let p = project(&format!(
        "{TYPES}
fn wrap(p: P) -> W {{ return W {{ inner: p }}; }}
fn step(w: W, acc: P, i: Int) -> Int {{
  let previous = w.inner.x;
  return step(wrap(acc), P {{ ...acc, x: i }}, i + previous);
}}
fn main() -> ExitCode {{
  let a = P {{ x: 1i, y: 2i }};
  return ExitCode.Failure {{ code: step(W {{ inner: a }}, a, 1i) }};
}}"
    ));
    refuses_overwrite(p, "step");
}

#[test]
fn tail_argument_returned_by_identity_needs_a_copy() {
    let mut p = project(&format!(
        "{TYPES}
fn grow(acc: P, i: Int) -> Int {{ return acc.x + i; }}
fn start(source: P) -> Int {{
  let b = id(source);
  return grow(b, 0i);
}}
fn main() -> ExitCode {{
  return ExitCode.Failure {{ code: start(P {{ x: 1i, y: 2i }}) }};
}}"
    ));
    let text = print_program(&p);
    let start = p.functions.iter_mut().find(|f| f.name == "start").unwrap();
    let BlockEnd::TailCall(tail) = &mut start.body.end else {
        panic!()
    };
    assert_eq!(tail.arg_modes[0], ArgMode::Fresh);
    assert_eq!(
        start.locals[1].ownership,
        Ownership::Borrowed,
        "[memory.value.semantics]\n{text}"
    );
    start.body.statements.pop();
    tail.call.args[0] = Operand::Local {
        local: LocalId(1),
        last_use: true,
    };
    assert!(validate(&p).unwrap_err().contains("cannot be proven"));
    let start = p.functions.iter_mut().find(|f| f.name == "start").unwrap();
    start.locals[1].ownership = Ownership::Owned;
    assert!(validate(&p).is_err());
}

#[test]
fn collections_and_nested_blocks_retain_their_inputs() {
    for (before, after) in [
        ("let w = [a];", "match w { [first] => first.x, _ => 0i }"),
        (
            "let w = #{ 0i: a };",
            "match Map.get(w, 0i) { Option.Some { value } => value.x, Option.None => 0i }",
        ),
        (
            "let w = #[a];",
            "match Set.contains(w, c) { true => 1i, false => 0i }",
        ),
        ("let w = { return a; };", "w.x"),
        ("let r = W { inner: a }; let w = id(r.inner);", "w.x"),
    ] {
        refuses_overwrite(straight(before, "a", after), "main");
    }
}

#[test]
fn pending_mapper_needs_an_independent_copy_of_local_storage() {
    let mut p = project(
        r#"type Low = | Failed;
type Wrapped = | Around { code: Int };
fails Low
fn inner() -> Int { fail Low.Failed; }
fails Wrapped
fn outer(n: Int, borrowed: Array<Int>) -> Int {
  let local = [n, n];
  return try inner() else (_) => Wrapped.Around { code: Array.length(local) + Array.length(borrowed) + n };
}
fn main() -> ExitCode {
  let _ = catch outer(4i, [1i]);
  return ExitCode.Success;
}"#,
    );
    let text = print_program(&p);
    let outer = p.functions.iter_mut().find(|f| f.name == "outer").unwrap();
    let BlockEnd::TailCall(tail) = &mut outer.body.end else {
        panic!("{text}")
    };
    let FailAction::Map { captures, .. } = &mut tail.call.on_failure[0].action else {
        panic!("{text}")
    };
    assert_eq!(
        outer.body.statements.len(),
        2,
        "[memory.scope.free]\n{text}"
    );
    let Stmt::Let {
        local,
        value: Expr::Call(copy),
        ..
    } = outer.body.statements.pop().unwrap()
    else {
        panic!("{text}")
    };
    let copied = captures
        .iter_mut()
        .find(|v| matches!(v, Operand::Local { local: l, .. } if *l == local))
        .unwrap();
    *copied = copy.args[0].clone();
    assert!(validate(&p).unwrap_err().contains("mapper capture"));
}
