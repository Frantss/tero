mod support;

use support::*;

const SOURCE: &str = "from \"@tero/host\" import { Clock };

type LampEvent =
  | Toggle
  | Break;

type LampContext = {
  flips: Int,
  limit: Duration,
};

type Refusal =
  | Broken;

needs Clock
machine Lamp(limit: Duration) -> Machine<LampContext, LampEvent, Refusal> {
  initial {
    return LampContext { flips: 0i, limit };
  }

  start state Dark {
    on LampEvent.Toggle => Lit { brightness: 1i } set { flips: context.flips + 1i };
    on LampEvent.Break => reject Refusal.Broken;
  }

  state Lit { brightness: Int } {
    after context.limit => Dark;
    on LampEvent.Toggle => stay;
    on LampEvent.Break => Dark;
  }
}

needs Lamp
fails MachineEnded
fn flips(lamp: Address<Lamp>) -> Int {
  try Lamp.send(lamp, LampEvent.Toggle);
  let current = try Lamp.snapshot(lamp);
  return current.context.flips;
}

needs Clock
fails MachineEnded
fn run() -> Int {
  with Lamp.run();
  let lamp = Lamp.start(Duration.seconds(5i));
  return try flips(lamp);
}

fn main() -> ExitCode {
  return ExitCode.Success;
}
";

const OUTBOX: &str = "type Email = {
  to: String,
};

type MailFailure =
  | Rejected { reason: String }
  | Unreachable;

effect Mailer {
  fails MailFailure
  send(email: Email) -> Unit;
}

type OutboxContext = {
  waiting: Array<Email>,
};

type OutboxEvent =
  | Queue { email: Email };

needs Mailer
machine Outbox() -> Machine<OutboxContext, OutboxEvent, Never> {
  initial {
    return OutboxContext { waiting: [] };
  }

  start state Idle {
    on OutboxEvent.Queue { email } => Sending { email };
  }

  state Sending { email: Email } {
    work catch Mailer.send(email) {
      Result.Ok { ... } | Result.Err { error: MailFailure.Rejected { ... } | MailFailure.Unreachable } => match context.waiting {
        [next, ...rest] => Sending { email: next } set { waiting: rest },
        [] => Idle,
      },
    }
    on OutboxEvent.Queue { email: queued } => stay set { waiting: [...context.waiting, queued] };
  }
}

fn main() -> ExitCode {
  return ExitCode.Success;
}
";

fn lowered(source: &str) -> tero_core::Program {
    let mut project = read_program("hello");
    project.insert("app/main.tero", source);
    let compilation = tero_driver::compile_rooted(
        &project,
        tero_base::BuildMode::Program,
        tero_driver::Stop::AfterLower,
        tero_base::Roots::Every,
    );
    let rendered: Vec<String> = compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect();
    assert!(rendered.is_empty(), "{rendered:#?}");
    compilation.core.expect("a lowered program")
}

fn variants(program: &tero_core::Program, ty: tero_core::TypeId) -> Vec<String> {
    match &program.types[ty.0 as usize].kind {
        tero_core::TypeKind::Sum { variants } => variants
            .iter()
            .map(|variant| variant.name.clone())
            .collect(),
        other => panic!("not a sum: {other:?}"),
    }
}

fn kinds(program: &tero_core::Program) -> Vec<tero_core::FunctionKind> {
    program
        .functions
        .iter()
        .map(|function| function.kind)
        .collect()
}

#[test]
fn a_machine_lowers_to_a_machine_with_its_states_in_order() {
    let program = lowered(SOURCE);
    assert_eq!(program.machines.len(), 1);
    let machine = &program.machines[0];
    assert_eq!(machine.name, "Lamp");
    assert_eq!(machine.start, 0);
    let names: Vec<&str> = machine
        .states
        .iter()
        .map(|state| state.name.as_str())
        .collect();
    assert_eq!(names, ["Dark", "Lit"]);
    assert!(machine.states.iter().all(|state| !state.is_final));
    assert!(machine.initial.is_some());
    assert_eq!(machine.evidence.len(), 1);
    assert_eq!(
        program.capabilities[machine.evidence[0].0 as usize].name,
        "Clock"
    );
}

#[test]
fn the_outcome_has_stay_then_one_enter_per_state_then_reject() {
    let program = lowered(SOURCE);
    let machine = &program.machines[0];
    assert_eq!(
        variants(&program, machine.outcome),
        ["Stay", "EnterDark", "EnterLit", "Reject"]
    );
}

#[test]
fn the_callbacks_have_the_kinds_and_parameters_of_the_contract() {
    let program = lowered(SOURCE);
    let machine = &program.machines[0];
    let on_event = machine.states[1].on_event.expect("an event function");
    let function = &program.functions[on_event.0 as usize];
    assert!(matches!(
        function.kind,
        tero_core::FunctionKind::MachineOnEvent { state: 1, .. }
    ));
    assert_eq!(function.params.len(), 4);
    assert_eq!(function.result, machine.outcome);
    let timer = &machine.states[1].timers[0];
    let duration = &program.functions[timer.duration.0 as usize];
    let outcome = &program.functions[timer.outcome.0 as usize];
    assert!(matches!(
        duration.kind,
        tero_core::FunctionKind::MachineTimerDuration {
            state: 1,
            timer: 0,
            ..
        }
    ));
    assert!(matches!(
        outcome.kind,
        tero_core::FunctionKind::MachineTimerOutcome {
            state: 1,
            timer: 0,
            ..
        }
    ));
    assert_eq!(duration.params.len(), 3);
    assert_eq!(outcome.result, machine.outcome);
    assert!(machine.states[0].timers.is_empty());
    assert!(machine.states[0].work.is_none());
}

#[test]
fn a_machine_operation_is_a_machine_call_and_a_run_region_installs_the_machine() {
    let program = lowered(SOURCE);
    let core = tero_core::print_program(&program);
    for operation in ["start", "send", "snapshot"] {
        assert!(
            core.contains(&format!("call machine m0.{operation} ")),
            "{operation}\n{core}"
        );
    }
    assert!(core.contains("h0 Lamp.run -> c0 machine_run m0"), "{core}");
    assert!(
        core.contains("with r0 h0() evidence [param 0] suspends true"),
        "{core}"
    );
    let snapshot = core
        .lines()
        .find(|line| line.contains("m0.snapshot"))
        .expect("a snapshot call");
    assert!(snapshot.contains(" suspends"), "{snapshot}");
    let send = core
        .lines()
        .find(|line| line.contains("m0.send"))
        .expect("a send call");
    assert!(!send.contains(" suspends"), "{send}");
}

#[test]
fn a_snapshot_is_a_record_of_the_state_and_the_context() {
    let program = lowered(SOURCE);
    let snapshot = program
        .types
        .iter()
        .find(|definition| definition.name == "Snapshot")
        .expect("a snapshot type");
    match &snapshot.kind {
        tero_core::TypeKind::Record { fields } => {
            let names: Vec<&str> = fields.iter().map(|field| field.name.as_str()).collect();
            assert_eq!(names, ["state", "context"]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_state_with_work_gets_a_start_and_an_outcome_function() {
    let program = lowered(OUTBOX);
    let machine = &program.machines[0];
    assert_eq!(
        variants(&program, machine.outcome),
        ["Stay", "EnterIdle", "EnterSending", "Reject"]
    );
    assert!(machine.states[0].work.is_none());
    let work = machine.states[1].work.as_ref().expect("work");
    let start = &program.functions[work.start.0 as usize];
    let outcome = &program.functions[work.outcome.0 as usize];
    assert!(matches!(
        start.kind,
        tero_core::FunctionKind::MachineWorkStart { state: 1, .. }
    ));
    assert!(matches!(
        outcome.kind,
        tero_core::FunctionKind::MachineWorkOutcome { state: 1, .. }
    ));
    assert_eq!(start.params.len(), 3);
    assert_eq!(outcome.params.len(), 4);
    assert_eq!(outcome.result, machine.outcome);
    assert_eq!(
        program.types[outcome.locals[outcome.params[3].0 as usize].ty.0 as usize].name,
        "Result"
    );
    assert_eq!(
        kinds(&program)
            .iter()
            .filter(|kind| matches!(kind, tero_core::FunctionKind::MachineOnEvent { .. }))
            .count(),
        2
    );
}

#[test]
fn an_unused_machine_is_lowered_when_every_declaration_is_rooted() {
    let program = lowered(OUTBOX);
    assert_eq!(program.machines.len(), 1);
    assert!(program.handlers.is_empty());
}

fn shape(name: &str, n: usize) -> String {
    let (events, states) = match name {
        "states" => {
            let states: String = (0..n)
                .map(|i| {
                    format!(
                        "  {}state S{i} {{\n    on Event.Go => S{};\n  }}\n\n",
                        if i == 0 { "start " } else { "" },
                        (i + 1) % n
                    )
                })
                .collect();
            ("| Go".to_string(), states)
        }
        _ => {
            let events: String = (0..n).map(|i| format!("| E{i} ")).collect();
            let lines: String = (0..n)
                .map(|i| format!("    on Event.E{i} => stay;\n"))
                .collect();
            (events, format!("  start state Only {{\n{lines}  }}\n\n"))
        }
    };
    format!(
        "type Event = {events};\n\nmachine Many() -> Machine<Unit, Event, Never> {{\n{states}}}\n\nfn main() -> ExitCode {{\n  with Many.run();\n  let _ = Many.start();\n  return ExitCode.Success;\n}}\n"
    )
}

fn measure(name: &str, n: usize) -> [usize; 2] {
    let source = shape(name, n);
    tero_core::work::take();
    lowered(&source);
    let counts = tero_core::work::take();
    eprintln!("{name} {n} {counts:?}");
    counts
}

#[test]
fn lowering_work_scales_with_the_states_and_the_events_of_a_machine() {
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| {
            for name in ["states", "events"] {
                let before = measure(name, 250);
                let after = measure(name, 1_000);
                for (pass, (a, b)) in ["analysis", "validation"]
                    .into_iter()
                    .zip(before.into_iter().zip(after))
                {
                    assert!(a >= 250 && b > a && b <= 6 * a, "{name} {pass}: {a} -> {b}");
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn machine_failure_routes_check_the_mapper_captures_and_exit() {
    use tero_core::{Callee, Expr, FailAction, FailExit, MachineOperation, RegionId, Stmt};

    let program = lowered(&SOURCE.replace(
        "fn main()",
        r#"type Notice = | Stopped { text: String };
needs Lamp
fails Notice
fn notify(lamp: Address<Lamp>, label: String) -> Int {
  try Lamp.send(lamp, LampEvent.Toggle) else (_) => Notice.Stopped { text: label };
  return 1i;
}
fn main()"#,
    ));
    tero_core::validate(&program).unwrap();
    for expected in ["captures or evidence", "not enclosing"] {
        let mut forged = program.clone();
        let notify = forged
            .functions
            .iter_mut()
            .find(|f| f.name == "notify")
            .unwrap();
        let (Stmt::Let { value, .. } | Stmt::Do { value, .. }) =
            notify.body.statements.last_mut().unwrap();
        let Expr::Call(call) = value else { panic!() };
        assert!(matches!(
            call.callee,
            Callee::Machine {
                operation: MachineOperation::Send,
                ..
            }
        ));
        let FailAction::Map { captures, exit, .. } = &mut call.on_failure[0].action else {
            panic!()
        };
        assert_eq!(captures.len(), 1);
        if expected == "not enclosing" {
            *exit = FailExit::Catch(RegionId(99));
        } else {
            captures.clear();
        }
        let error = tero_core::validate(&forged).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
}
