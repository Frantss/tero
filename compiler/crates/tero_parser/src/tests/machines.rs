use tero_ast::{ExprKind, Item, MachineDecl, StateItem, StateKind, TransitionTarget};

use super::support::{accepts, rejects};

fn machine(source: &str) -> MachineDecl {
    let mut ast = accepts(source);
    assert_eq!(ast.items.len(), 1);
    match ast.items.remove(0) {
        Item::Machine(machine) => machine,
        other => panic!("a machine, found {other:?}"),
    }
}

const TURNSTILE: &str =
    "machine Turnstile ( ) -> Machine<TurnstileContext , TurnstileEvent , Never> {
  initial { return TurnstileContext { passes : 0i } ; }
  start state Locked {
    on TurnstileEvent . Coin => Unlocked ;
    on TurnstileEvent . Push => stay ;
  }
  state Unlocked {
    on TurnstileEvent . Coin => stay ;
    on TurnstileEvent . Push => Locked set { passes : context . passes + 1i } ;
  }
}";

#[test]
fn a_machine_has_initial_and_states() {
    let machine = machine(TURNSTILE);
    assert_eq!(machine.name.text, "Turnstile");
    assert!(machine.initial.is_some());
    assert_eq!(machine.states.len(), 2);
    assert_eq!(machine.states[0].kind, StateKind::Start);
    assert_eq!(machine.states[1].kind, StateKind::Plain);
    assert!(machine.context.span.start < machine.event.span.start);
}

#[test]
fn on_lines_hold_transitions_stay_and_set() {
    let machine = machine(TURNSTILE);
    let StateItem::On(first) = &machine.states[0].items[0] else {
        panic!("an on line");
    };
    let ExprKind::Transition(transition) = &first.outcome.kind else {
        panic!("a transition");
    };
    assert!(matches!(
        &transition.target,
        TransitionTarget::State { name, fields: None } if name.text == "Unlocked"
    ));
    let StateItem::On(last) = &machine.states[1].items[1] else {
        panic!("an on line");
    };
    let ExprKind::Transition(transition) = &last.outcome.kind else {
        panic!("a transition");
    };
    assert_eq!(transition.set.as_ref().expect("set").len(), 1);
}

#[test]
fn a_machine_without_initial_and_with_final_states() {
    let machine = machine(
        "machine Lamp ( ) -> Machine<Unit , LampEvent , Never> {
  start state Dark { on LampEvent . Toggle => Lit ; }
  state Lit { on LampEvent . Toggle => Dark ; }
  final state Broken ;
}",
    );
    assert!(machine.initial.is_none());
    assert_eq!(machine.states[2].kind, StateKind::Final);
}

#[test]
fn needs_lines_and_parameters_belong_to_the_machine() {
    let machine = machine(
        "needs Clock , Payments
machine OrderWorkflow ( order_id : OrderId , retry_delay : Duration ) -> Machine<OrderContext , OrderEvent , OrderRejection> {
  initial { return OrderContext { order_id , retry_delay } ; }
  start state Created { on OrderEvent . Cancel => Cancelled ; }
  final state Cancelled ;
}",
    );
    assert_eq!(machine.needs.as_ref().expect("needs").len(), 2);
    assert_eq!(machine.params.len(), 2);
}

#[test]
fn a_state_has_fields_work_after_and_on_items() {
    let machine = machine(
        "machine M ( ) -> Machine<C , E , R> {
  start state Created { on E . Pay => Paying { attempt : 1i } ; }
  state Paying { attempt : Int } {
    work catch Payments . charge ( context . order_id ) {
      Result . Ok { ... } => Paid ,
      Result . Err { error : PaymentFailure . Declined | PaymentFailure . Unreachable } when attempt <= 3i => WaitingToRetry { attempt } ,
      Result . Err { error : PaymentFailure . Declined | PaymentFailure . Unreachable } => Cancelled ,
    }
    after context . retry_delay => Paying { attempt : attempt + 1i } ;
    on E . Ship | E . Deliver => reject R . NotPaid ;
    on E . Cancel => Cancelled ;
  }
  state Paid { }
  state WaitingToRetry { attempt : Int } { }
  state Cancelled { }
}",
    );
    let paying = &machine.states[1];
    assert_eq!(paying.fields.len(), 1);
    assert_eq!(paying.items.len(), 4);
    let StateItem::Work(work) = &paying.items[0] else {
        panic!("work");
    };
    assert_eq!(work.arms.len(), 3);
    assert!(work.arms[1].guard.is_some());
    assert!(matches!(work.call.kind, ExprKind::Call(_)));
    assert!(matches!(&paying.items[1], StateItem::After(_)));
    let StateItem::On(reject) = &paying.items[2] else {
        panic!("an on line");
    };
    assert!(matches!(reject.outcome.kind, ExprKind::Reject(_)));
}

#[test]
fn several_timers_in_one_state_all_parse() {
    let machine = machine(
        "machine M ( ) -> Machine<Unit , E , Never> {
  start state S {
    after a => T ;
    after b => S ;
    on E . X => stay ;
  }
  state T { }
}",
    );
    let after_count = machine.states[0]
        .items
        .iter()
        .filter(|item| matches!(item, StateItem::After(_)))
        .count();
    assert_eq!(after_count, 2);
}

#[test]
fn an_outcome_may_be_a_match_whose_arms_are_transitions() {
    let machine = machine(
        "machine Outbox ( ) -> Machine<C , E , Never> {
  start state Idle { on E . Queue { email } => Sending { email } ; }
  state Sending { email : Email } {
    work catch Mailer . send ( email ) {
      Result . Ok { ... } => match context . waiting {
        [ next , ... rest ] => Sending { email : next } set { waiting : rest } ,
        [ ] => Idle ,
      } ,
    }
    on E . Queue { email : queued } => stay set { waiting : [ ... context . waiting , queued ] } ;
  }
}",
    );
    let StateItem::Work(work) = &machine.states[1].items[0] else {
        panic!("work");
    };
    let tero_ast::Body::Expr(value) = &work.arms[0].body else {
        panic!("an expression arm");
    };
    let ExprKind::Match(matched) = &value.kind else {
        panic!("a match");
    };
    let tero_ast::Body::Expr(first) = &matched.arms[0].body else {
        panic!("an expression arm");
    };
    assert!(matches!(first.kind, ExprKind::Transition(_)));
}

#[test]
fn an_on_line_outcome_may_be_a_match() {
    accepts(
        "machine M ( ) -> Machine<Unit , E , Never> {
  start state S { on E . X => match context . n { 1i => S , _ => stay } ; }
}",
    );
}

#[test]
fn reject_is_an_outcome_inside_a_match_arm_of_an_outcome() {
    let machine = machine(
        "machine M ( ) -> Machine<Unit , E , R> {
  start state S { on E . X => match context . n { true => reject R . A , false => stay } ; }
}",
    );
    let StateItem::On(line) = &machine.states[0].items[0] else {
        panic!("an on line");
    };
    let ExprKind::Match(matched) = &line.outcome.kind else {
        panic!("a match");
    };
    let tero_ast::Body::Expr(first) = &matched.arms[0].body else {
        panic!("an expression arm");
    };
    assert!(matches!(first.kind, ExprKind::Reject(_)));
}

#[test]
fn reject_in_a_work_arm_parses_and_the_checker_enforces_the_events_only_rule() {
    accepts(
        "machine M ( ) -> Machine<Unit , E , R> {
  start state S { work catch P . go ( ) { Result . Ok { ... } => reject R . A } }
}",
    );
}

#[test]
fn a_fails_line_above_a_machine_breaks_the_no_fails_rule() {
    rejects(
        "fails PaymentFailure\nmachine Lamp ( ) -> Machine<Unit , E , Never> { start state S { on E . X => stay ; } }",
        "machines.decl.no_fails",
    );
}

#[test]
fn a_generic_machine_is_undecided() {
    rejects(
        "machine Lamp<T> ( ) -> Machine<Unit , E , Never> { start state S { } }",
        "machines.decl.generic undecided",
    );
}

#[test]
fn a_machine_without_the_machine_type_breaks_the_form_rule() {
    rejects(
        "machine Lamp ( ) -> Unit { start state S { } }",
        "machines.decl.form",
    );
    rejects(
        "machine Lamp ( ) -> Machine<A , B> { start state S { } }",
        "machines.decl.form",
    );
}

#[test]
fn a_start_state_with_fields_breaks_the_start_rule() {
    rejects(
        "machine M ( ) -> Machine<C , E , R> { start state Paying { attempt : Int } { on E . X => stay ; } }",
        "machines.state.start",
    );
}

#[test]
fn a_final_state_with_a_block_breaks_the_final_rule() {
    rejects(
        "machine M ( ) -> Machine<C , E , R> { start state S { } final state Delivered { on E . X => stay ; } }",
        "machines.state.final",
    );
}

#[test]
fn work_without_catch_breaks_the_work_rule() {
    rejects(
        "machine M ( ) -> Machine<C , E , R> { start state S { work Payments . charge ( x ) { Result . Ok { ... } => S , } } }",
        "machines.work.catch",
    );
}

#[test]
fn reject_with_set_breaks_the_no_set_rule() {
    rejects(
        "machine M ( ) -> Machine<C , E , R> { start state S { on E . X => reject R . A set { n : 1i } ; } }",
        "machines.reject.no_set",
    );
}

#[test]
fn fail_in_a_machine_outcome_breaks_the_no_fail_rule() {
    rejects(
        "machine M ( ) -> Machine<C , E , R> { start state S { on E . X => fail F . A ; } }",
        "machines.transition.no_fail",
    );
}

#[test]
fn a_contextual_word_is_a_reserved_name_inside_a_machine() {
    rejects(
        "machine M ( ) -> Machine<C , E , R> { start state S { on E . Add { after } => stay set { total : context . total + after } ; } }",
        "names.keyword.contextual_inside",
    );
    rejects(
        "machine M ( ) -> Machine<C , E , R> { initial { let context = C { } ; return context ; } start state S { } }",
        "names.keyword.contextual_inside",
    );
}

#[test]
fn contextual_words_are_ordinary_names_outside_a_machine() {
    accepts(
        "type CounterEvent = | Add { after : Int } ;\nfn f ( ended : Ended ) -> Int { let state = ended . state ; return OrderWorkflow . start ( state ) ; }",
    );
}

#[test]
fn a_machine_word_after_a_dot_inside_a_machine_is_undecided() {
    rejects(
        "machine M ( ) -> Machine<C , E , R> { start state S { on E . X => stay set { n : context . state } ; } }",
        "names.keyword.contextual_field undecided",
    );
}

#[test]
fn context_is_readable_inside_a_machine() {
    accepts(
        "machine M ( ) -> Machine<C , E , R> { start state S { on E . X => stay set { n : context . n + 1i } ; } }",
    );
}

#[test]
fn a_semicolon_after_a_machine_breaks_the_block_declaration_rule() {
    rejects(
        "machine M ( ) -> Machine<C , E , R> { start state S { } } ;",
        "lexical.end.block_declaration",
    );
}

#[test]
fn an_on_line_without_a_semicolon_breaks_the_on_rule() {
    rejects(
        "machine M ( ) -> Machine<C , E , R> { start state S { on E . X => stay } }",
        "machines.on.form",
    );
}
