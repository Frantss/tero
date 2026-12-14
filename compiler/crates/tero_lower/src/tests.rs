use tero_types::{Decision, DecisionPlan, Place, Projection, Test};

use crate::fixture::{Fixture, build};

const HOST: &str = "from \"@tero/host\" import { Console, native_console };\n";

fn fixture(source: &str) -> Fixture {
    build(&[("app/main.tero", source)])
}

fn lower_fixture(fixture: &Fixture) -> tero_core::Program {
    match fixture.lower() {
        Ok(program) => program,
        Err(error) => panic!("lowering failed: {}", error.message),
    }
}

fn lowered(source: &str) -> tero_core::Program {
    lower_fixture(&fixture(source))
}

fn assert_core(program: &tero_core::Program, expected: &str) {
    let actual = tero_core::print_program(program);
    assert_eq!(actual, expected, "\nactual:\n{actual}");
    tero_core::validate(program).expect("a valid program");
}

fn place(scrutinee: u32, path: Vec<Projection>) -> Place {
    Place { scrutinee, path }
}

fn arm(index: u32) -> Decision {
    Decision::Arm {
        arm: index,
        bindings: vec![],
        guarded: false,
        otherwise: None,
    }
}

fn single_plan(fixture: &mut Fixture, site: usize, scrutinee: &str, arms: u32, tree: Decision) {
    let ty = fixture.ty_of(scrutinee, &[]);
    fixture.set_plan(
        site,
        DecisionPlan {
            scrutinees: vec![ty],
            arms,
            templates: vec![],
            tree,
        },
    );
}

#[test]
fn hello_prints_a_line_and_exits_with_success() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  Console.print("Hello, Tero");
  return ExitCode.Success;
}
"#,
    );
    assert_core(
        &program,
        r#"types
  t0 sum ExitCode = Success | Failure { code: Int }
  t1 Int
  t2 Unit
  t3 String
capabilities
  c0 Console host Console
    slot 0 print<>(String) -> Unit
handlers
  h0 native_console -> c0 host Console
entry f0
fn f0 main() -> ExitCode
  kind Entry; suspends false; tail_group -
  instance main <> []
  evidence []; captures []; fails []
  local l0 _variant: ExitCode owned
  body source {
    yield with r0 h0() evidence [] suspends false -> ExitCode {
      body source {
        do call operation c0.0 via region 0("Hello, Tero") -> Unit defects [host.console.no_fail]
        let l0 = variant ExitCode#0 ()
        yield l0!
      }
    }
  }
"#,
    );
}

#[test]
fn an_int_and_a_string_are_interpolated() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let count = 3i;
  let name = "Tero";
  Console.print("Hello, {name} {count}");
  return ExitCode.Success;
}
"#,
    );
    assert_core(
        &program,
        r#"types
  t0 sum ExitCode = Success | Failure { code: Int }
  t1 Int
  t2 Unit
  t3 String
capabilities
  c0 Console host Console
    slot 0 print<>(String) -> Unit
handlers
  h0 native_console -> c0 host Console
entry f0
fn f0 main() -> ExitCode
  kind Entry; suspends false; tail_group -
  instance main <> []
  evidence []; captures []; fails []
  local l0 _text: String owned
  local l1 _variant: ExitCode owned
  body source {
    yield with r0 h0() evidence [] suspends false -> ExitCode {
      body source {
        let l0 = interpolate "Hello, " {"Tero": String} " " {3i: Int}
        do call operation c0.0 via region 0(l0!) -> Unit defects [host.console.no_fail]
        let l1 = variant ExitCode#0 ()
        yield l1!
      }
    }
  }
"#,
    );
}

#[test]
fn int_arithmetic_carries_a_defect_site_and_literals_fold() {
    let program = lowered(
        r#"fn arithmetic(a: Int, b: Int) -> Int {
  let sum = a + b;
  let difference = a - b;
  let product = sum * difference;
  let quotient = product / 2i;
  let negated = -quotient;
  return negated + -7i;
}

fn main() -> ExitCode {
  let result = arithmetic(8i, 3i);
  return ExitCode.Failure { code: result };
}
"#,
    );
    assert_core(
        &program,
        r#"types
  t0 sum ExitCode = Success | Failure { code: Int }
  t1 Int
capabilities
handlers
entry f0
fn f0 main() -> ExitCode
  kind Entry; suspends false; tail_group -
  instance main <> []
  evidence []; captures []; fails []
  local l0 result: Int scalar
  local l1 _variant: ExitCode owned
  body source {
    let l0 = call f1(8i, 3i) -> Int
    let l1 = variant ExitCode#1 (l0!)
    yield l1!
  }
fn f1 arithmetic(l0: Int, l1: Int) -> Int
  kind Declared; suspends false; tail_group -
  instance arithmetic <> []
  evidence []; captures []; fails []
  local l0 a: Int scalar
  local l1 b: Int scalar
  local l2 sum: Int scalar
  local l3 difference: Int scalar
  local l4 product: Int scalar
  local l5 quotient: Int scalar
  local l6 negated: Int scalar
  local l7 _value: Int scalar
  body source {
    let l2 = intadd l0, l1 defect memory.defect.overflow
    let l3 = intsubtract l0!, l1! defect memory.defect.overflow
    let l4 = intmultiply l2!, l3! defect memory.defect.overflow
    let l5 = intdivide l4!, 2i defect memory.defect.overflow
    let l6 = intnegate l5! defect expressions.arithmetic.negate_overflow
    let l7 = intadd l6!, -7i defect memory.defect.overflow
    yield l7!
  }
"#,
    );
}

#[test]
fn a_function_call_passes_its_arguments_and_returns_a_value() {
    let program = lowered(
        r#"from "@tero/host" import { Console, native_console };

fn double(value: Int) -> Int {
  return value * 2i;
}

fn main() -> ExitCode {
  with native_console();
  let total = double(21i);
  Console.print("total {total}");
  return ExitCode.Success;
}
"#,
    );
    assert_core(
        &program,
        r#"types
  t0 sum ExitCode = Success | Failure { code: Int }
  t1 Int
  t2 Unit
  t3 String
capabilities
  c0 Console host Console
    slot 0 print<>(String) -> Unit
handlers
  h0 native_console -> c0 host Console
entry f0
fn f0 main() -> ExitCode
  kind Entry; suspends false; tail_group -
  instance main <> []
  evidence []; captures []; fails []
  local l0 total: Int scalar
  local l1 _text: String owned
  local l2 _variant: ExitCode owned
  body source {
    yield with r0 h0() evidence [] suspends false -> ExitCode {
      body source {
        let l0 = call f1(21i) -> Int
        let l1 = interpolate "total " {l0!: Int}
        do call operation c0.0 via region 0(l1!) -> Unit defects [host.console.no_fail]
        let l2 = variant ExitCode#0 ()
        yield l2!
      }
    }
  }
fn f1 double(l0: Int) -> Int
  kind Declared; suspends false; tail_group -
  instance double <> []
  evidence []; captures []; fails []
  local l0 value: Int scalar
  local l1 _value: Int scalar
  body source {
    let l1 = intmultiply l0!, 2i defect memory.defect.overflow
    yield l1!
  }
"#,
    );
}

#[test]
fn the_hello_program_of_the_repository_lowers_like_the_snapshot() {
    let program = lowered(include_str!("../../../programs/hello/app/main.tero"));
    let text = tero_core::print_program(&program);
    assert!(text.contains(r#"do call operation c0.0 via region 0("Hello, Tero") -> Unit defects [host.console.no_fail]"#));
    assert!(text.contains("h0 native_console -> c0 host Console"));
    assert!(text.contains("yield with r0 h0() evidence [] suspends false -> ExitCode"));
}

#[test]
fn a_self_tail_call_ends_its_block_with_scalar_modes() {
    let mut f = fixture(&format!(
        "{HOST}
fn sum_to(remaining: Int, total: Int) -> Int {{
  return match remaining {{
    ..=0i => total,
    _ => sum_to(remaining - 1i, total + remaining),
  }};
}}

fn main() -> ExitCode {{
  with native_console();
  let count = sum_to(10i, 0i);
  Console.print(\"sum {{count}}\");
  return ExitCode.Success;
}}
"
    ));
    single_plan(
        &mut f,
        0,
        "Int",
        2,
        Decision::Test {
            place: place(0, vec![]),
            test: Test::IntRange {
                low: i64::MIN,
                high: 0,
            },
            then: Box::new(arm(0)),
            otherwise: Box::new(arm(1)),
        },
    );
    let program = lower_fixture(&f);
    let sum_to = &program.functions[1];
    assert_eq!(sum_to.tail_group, Some(0));
    let text = tero_core::print_program(&program);
    assert!(
        text.contains("tailcall call f1(l2!, l3!) -> Int modes [scalar, scalar]"),
        "{text}"
    );
    assert!(program.functions[0].tail_group.is_none());
}

#[test]
fn a_call_in_tail_position_under_a_with_is_an_ordinary_call() {
    let program = lowered(&format!(
        "{HOST}
fn once(value: Int) -> Int {{
  with native_console();
  Console.print(\"once\");
  return twice(value);
}}

fn twice(value: Int) -> Int {{
  return value * 2i;
}}

fn main() -> ExitCode {{
  let result = once(4i);
  return ExitCode.Failure {{ code: result }};
}}
"
    ));
    let text = tero_core::print_program(&program);
    assert!(!text.contains("tailcall"), "{text}");
    assert!(program.functions.iter().all(|f| f.tail_group.is_none()));
}

#[test]
fn a_call_in_tail_position_without_a_handler_is_a_tail_call_into_the_group() {
    let program = lowered(
        r#"fn twice(value: Int) -> Int {
  return value * 2i;
}

fn once(value: Int) -> Int {
  return twice(value);
}

fn main() -> ExitCode {
  let result = once(4i);
  return ExitCode.Failure { code: result };
}
"#,
    );
    let text = tero_core::print_program(&program);
    assert!(text.contains("tailcall call"), "{text}");
    let groups: Vec<Option<u32>> = program.functions.iter().map(|f| f.tail_group).collect();
    assert_eq!(groups, vec![None, Some(0), Some(0)]);
}
