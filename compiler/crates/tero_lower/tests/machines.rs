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

needs Clock
fn run() -> Int {
  with Lamp.run();
  return 0i;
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
