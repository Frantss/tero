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
  return keep(source(), Array.empty());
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

fn closure_entry(body: &str) -> tero_core::Program {
    closure_program(&format!(
        "let size = (start) => count(items, start); {body}"
    ))
}

fn closure_program(body: &str) -> tero_core::Program {
    let program = lower_fixture(&fixture(&format!(
        r#"type Saved = {{ callback: (Int) => Int }};
fn count(items: Array<Int>, start: Int) -> Int {{
  return Array.length(items) + start;
}}

fn apply(next: (Int) => Int, n: Int) -> Int {{ return next(n); }}

fn run(items: Array<Int>) -> Int {{
  {body}
}}

fn main() -> ExitCode {{
  let answer = run([1i]);
  return ExitCode.Failure {{ code: apply((x) => x, answer) }};
}}"#
    )));
    tero_core::validate(&program).unwrap();
    let mut rederived = program.clone();
    assert!(tero_core::rederive(&mut rederived).is_empty());
    assert_eq!(rederived.functions, program.functions);
    program
}

fn captured(program: &tero_core::Program) -> usize {
    program
        .functions
        .iter()
        .position(|f| !f.captures.is_empty())
        .unwrap()
}

#[test]
fn ordinary_closure_inputs_are_borrowed_even_with_an_unrelated_tail_entry() {
    let program = closure_entry("let first = size(0i); return first + size(1i);");
    let size = &program.functions[captured(&program)];
    let apply = program
        .functions
        .iter()
        .find(|f| f.name == "apply")
        .unwrap();
    assert!(apply.tail_group.is_some());
    assert_eq!(size.tail_group, apply.tail_group);
    assert_eq!(tail_modes(size), [vec![ArgMode::Borrowed, ArgMode::Scalar]]);
}

#[test]
fn actual_tail_targets_and_mixed_uses_cannot_claim_borrowed_captures() {
    for body in [
        "return size(0i);",
        "let first = size(0i); return size(first);",
        "let first = size(0i); return apply(size, first);",
        "let first = size(0i); let alias = size; return alias(first);",
        "let keep = (x) => size(x); let first = size(0i); return apply(keep, first);",
        "let keep = match Array.length(items) { 0i => size, _ => (x) => x }; return apply(keep, 0i);",
    ] {
        rejects_borrowed_capture(closure_entry(body), body);
    }
}

#[test]
fn closures_stored_in_records_and_arrays_cannot_claim_borrowed_captures() {
    for body in [
        "let saved = Saved { callback: (x) => count(items, x) }; return apply(saved.callback, 0i);",
        "let saved = [(x) => count(items, x)]; return match saved { [keep] => apply(keep, 0i), _ => 0i };",
    ] {
        rejects_borrowed_capture(closure_program(body), body);
    }
}

fn rejects_borrowed_capture(mut program: tero_core::Program, body: &str) {
    let index = captured(&program);
    let size = &mut program.functions[index];
    assert_eq!(
        tail_modes(size),
        [vec![ArgMode::Fresh, ArgMode::Scalar]],
        "{body}"
    );
    let BlockEnd::TailCall(tail) = &mut size.body.end else {
        panic!("{body}")
    };
    let Some(tero_core::Stmt::Let {
        value: Expr::Call(copy),
        ..
    }) = size.body.statements.pop()
    else {
        panic!("{body}")
    };
    tail.call.args[0] = copy.args[0].clone();
    tail.arg_modes[0] = ArgMode::Borrowed;
    tail.frontiers.clear();
    let error = tero_core::validate(&program).unwrap_err();
    assert!(
        error.contains("ownership of tail argument 0 cannot be proven"),
        "{body}: {error}"
    );
}

#[test]
fn every_construction_must_stay_local_to_borrow_across_a_tail_call() {
    let mut program = closure_entry(
        "let other = (x) => Array.length(items) + x; let first = size(0i); return apply(other, first);",
    );
    let index = captured(&program);
    let run = program
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .unwrap();
    let mut sites = run
        .body
        .statements
        .iter_mut()
        .filter_map(|stmt| match stmt {
            tero_core::Stmt::Let {
                value: Expr::Closure { function, .. },
                ..
            } => Some(function),
            _ => None,
        });
    let size = *sites.next().unwrap();
    assert_eq!(size.0 as usize, index);
    *sites.next().unwrap() = size;
    let error = tero_core::validate(&program).unwrap_err();
    assert!(
        error.contains("ownership of tail argument 0 cannot be proven"),
        "{error}"
    );
    assert!(!tero_core::rederive(&mut program).is_empty());
    program.finalize();
    tero_core::validate(&program).unwrap();
    assert_eq!(
        tail_modes(&program.functions[index]),
        [vec![ArgMode::Fresh, ArgMode::Scalar]]
    );
}

fn transfer_program(body: &str, step: &str) -> tero_core::Program {
    let program = lower_fixture(&fixture(&format!(
        r#"fn apply(next: (Int, Array<Int>) => Array<Int>, n: Int, built: Array<Int>) -> Array<Int> {{
  {body}
}}
fn grow(n: Int, built: Array<Int>) -> Array<Int> {{
  return match n {{ 0i => built, _ => {step} }};
}}
fn main() -> ExitCode {{
  let answer = grow(3i, Array.empty());
  return ExitCode.Failure {{ code: Int.sum(answer) }};
}}"#
    )));
    tero_core::validate(&program).unwrap();
    let mut rederived = program.clone();
    assert!(tero_core::rederive(&mut rederived).is_empty());
    assert_eq!(rederived.functions, program.functions);
    program
}

const TRANSFER: &str = "apply((k, items) => grow(k - 1i, items), n, Array.append(built, n))";

#[test]
fn indirect_transfer_requires_an_owned_last_use_and_matching_entry() {
    let program = transfer_program("return next(n, built);", TRANSFER);
    let apply = program
        .functions
        .iter()
        .position(|f| f.name == "apply")
        .unwrap();
    let target = program
        .functions
        .iter()
        .position(|f| f.kind == FunctionKind::FunctionValue)
        .unwrap();
    let modes = [vec![ArgMode::Scalar, ArgMode::OwnedPassThrough]];
    assert_eq!(tail_modes(&program.functions[apply]), modes);
    assert_eq!(tail_modes(&program.functions[target]), modes);
    let grow = program.functions.iter().find(|f| f.name == "grow").unwrap();
    assert_eq!(tail_modes(grow)[0][2], ArgMode::Reuses(grow.params[1]));
    for fault in [
        "missing",
        "wrong mode",
        "not last",
        "borrowed target",
        "second target",
    ] {
        let mut forged = program.clone();
        let BlockEnd::TailCall(tail) = &mut forged.functions[apply].body.end else {
            panic!()
        };
        match fault {
            "missing" => {
                tail.arg_modes.clear();
                tail.frontiers.clear();
            }
            "wrong mode" => tail.arg_modes[1] = ArgMode::Fresh,
            "not last" => {
                let tero_core::Operand::Local { last_use, .. } = &mut tail.call.args[1] else {
                    panic!()
                };
                *last_use = false;
            }
            "borrowed target" => {
                let f = &mut forged.functions[target];
                f.locals[f.params[1].0 as usize].ownership = Ownership::Borrowed;
            }
            _ => {
                let mut extra = forged.functions[target].clone();
                extra.instance.source.push_str(".extra");
                forged.functions.push(extra);
            }
        }
        let error = tero_core::validate(&forged).unwrap_err();
        assert!(error.contains("indirect transfer"), "{fault}: {error}");
    }
}

#[test]
fn indirect_transfer_rejects_modes_on_a_suspending_call() {
    let mut program = transfer_program("return next(n, built);", TRANSFER);
    let apply = program
        .functions
        .iter_mut()
        .find(|f| f.name == "apply")
        .unwrap();
    let BlockEnd::TailCall(tail) = &mut apply.body.end else {
        panic!()
    };
    assert_eq!(tail.arg_modes, [ArgMode::Scalar, ArgMode::OwnedPassThrough]);
    tail.call.suspends = true;
    let error = tero_core::validate(&program).unwrap_err();
    assert!(
        error.ends_with("indirect transfer requires a synchronous caller and call"),
        "{error}"
    );
}

#[test]
fn indirect_transfer_rejects_owned_entries_with_captures_or_deep_storage() {
    for (item, value, offset, expected) in [
        (
            "Int",
            "n",
            "n",
            "indirect transfer needs a capture-free target",
        ),
        (
            "String",
            "\"{n}\"",
            "1i",
            "indirect transfer needs one flat parameter",
        ),
    ] {
        let mut program = lowered(&format!(
            r#"fn apply(next: (Array<{item}>) => Int, items: Array<{item}>) -> Int {{
  return next(items);
}}
fn launch(n: Int) -> Int {{
  return apply((items) => Array.length(items) + {offset}, [{value}]);
}}
fn main() -> ExitCode {{
  return ExitCode.Failure {{ code: launch(3i) }};
}}"#
        ));
        tero_core::validate(&program).unwrap();
        let apply = program
            .functions
            .iter_mut()
            .find(|f| f.name == "apply")
            .unwrap();
        assert_eq!(
            apply.locals[apply.params[1].0 as usize].ownership,
            Ownership::Owned
        );
        let BlockEnd::TailCall(tail) = &mut apply.body.end else {
            panic!()
        };
        assert!(tail.arg_modes.is_empty());
        tail.arg_modes.push(ArgMode::OwnedPassThrough);
        let target = program
            .functions
            .iter_mut()
            .find(|f| f.kind == FunctionKind::FunctionValue)
            .unwrap();
        let param = &mut target.locals[target.params[0].0 as usize];
        assert_eq!(param.ownership, Ownership::Borrowed);
        param.ownership = Ownership::Owned;
        let error = tero_core::validate(&program).unwrap_err();
        assert_eq!(error, expected);
    }
}

#[test]
fn indirect_transfer_falls_back_for_aliases_mixed_sites_targets_and_captures() {
    for (body, step) in [
        (
            "let kept = [built]; return next(n + Array.length(kept), built);",
            TRANSFER,
        ),
        (
            "return match n { 1i => next(n, [2i]), _ => next(n, built) };",
            TRANSFER,
        ),
        (
            "return next(n, built);",
            "apply((k, items) => grow(n - 1i, items), n, Array.append(built, n))",
        ),
        (
            "return next(n, built);",
            "match n { 1i => apply((k, items) => items, n, built), _ => apply((k, items) => grow(k - 1i, items), n, Array.append(built, n)) }",
        ),
    ] {
        let program = transfer_program(body, step);
        let apply = program
            .functions
            .iter()
            .find(|f| f.name == "apply")
            .unwrap();
        assert!(
            tail_modes(apply).iter().all(Vec::is_empty),
            "{body}: {step}"
        );
        for f in program
            .functions
            .iter()
            .filter(|f| f.kind == FunctionKind::FunctionValue)
        {
            assert_eq!(
                f.locals[f.params[1].0 as usize].ownership,
                Ownership::Borrowed
            );
        }
    }
}

#[test]
fn indirect_transfer_falls_back_after_a_wait_even_with_an_owned_parameter() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };
needs Console
fn apply(next: (Array<Int>) => Array<Int>, items: Array<Int>) -> Array<Int> {
  let _ = Console.read_line();
  return next(items);
}
needs Console
fn launch(n: Int) -> Array<Int> {
  return apply((items) => Array.append(items, 1i), [n]);
}
fn main() -> ExitCode {
  with native_console();
  return ExitCode.Failure { code: Int.sum(launch(2i)) };
}"#,
    );
    let apply = program
        .functions
        .iter()
        .find(|f| f.name == "apply")
        .unwrap();
    assert!(apply.suspends);
    assert_eq!(
        apply.locals[apply.params[1].0 as usize].ownership,
        Ownership::Owned
    );
    assert_eq!(tail_modes(apply), [Vec::<ArgMode>::new()]);
}

#[test]
fn a_suspending_ordinary_closure_borrows_its_capture() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };
fn count(items: Array<Int>, start: Int) -> Int { return Array.length(items) + start; }
fn apply(next: (Int) => Int, n: Int) -> Int { return next(n); }
needs Console
fn run(items: Array<Int>) -> Int {
  let size = (start) => {
    let _ = Console.read_line();
    return count(items, start);
  };
  let first = size(0i);
  return apply((x) => x, first);
}
fn main() -> ExitCode {
  with native_console();
  return ExitCode.Failure { code: run([1i]) };
}"#,
    );
    let size = &program.functions[captured(&program)];
    assert!(size.suspends);
    let run = program.functions.iter().find(|f| f.name == "run").unwrap();
    assert!(run.body.statements.iter().any(|stmt| matches!(stmt,
        tero_core::Stmt::Let { value: Expr::Call(call), .. }
        if matches!(call.callee, tero_core::Callee::Closure(_)) && call.suspends
    )));
    assert_eq!(tail_modes(size), [vec![ArgMode::Borrowed, ArgMode::Scalar]]);
    tero_core::validate(&program).unwrap();
}
