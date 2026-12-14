mod support;

use support::{accepts, accepts_with_data, rejects, rejects_with_data};

#[test]
fn let_binds_a_value_and_a_block_value() {
    accepts_with_data(
        "fn stage_of(invoice: Invoice) -> Stage {\n  let stage = {\n    let days = 3i;\n    return Stage.Final { sent_on: invoice.due_date };\n  };\n  return stage;\n}\n",
    );
    accepts_with_data(
        "fn total(invoice: Invoice, tax: Decimal) -> Decimal {\n  let Invoice { amount, ... } = invoice;\n  let taxed = amount + tax;\n  return taxed;\n}\n",
    );
}

#[test]
fn a_block_gives_its_value_with_return() {
    rejects(
        "fn fee(amount: Decimal) -> Decimal {\n  let doubled = {\n    let sum = amount + amount;\n    sum;\n  };\n  return doubled;\n}\n",
        &["bindings.block.value"],
    );
    rejects(
        "fn is_positive(amount: Decimal) -> Bool {\n  let positive = amount > 0.0d;\n}\n",
        &["bindings.block.value"],
    );
    rejects(
        "fn answer() -> Int {\n  1i;\n}\n",
        &["bindings.block.value"],
    );
}

#[test]
fn return_is_the_last_statement_only() {
    rejects(
        "fn fee(amount: Decimal) -> Decimal {\n  let doubled = amount + amount;\n  return doubled;\n  return amount;\n}\n",
        &["bindings.block.return.last"],
    );
}

#[test]
fn a_unit_block_ends_without_return() {
    accepts("fn nothing(value: Int) -> Unit {\n  let doubled = value + value;\n}\n");
    rejects(
        "fn nothing() -> Unit {\n  return ();\n}\n",
        &["bindings.block.unit"],
    );
    rejects(
        "fn nothing(value: Int) -> Unit {\n  let doubled = value + value;\n  return ();\n}\n",
        &["bindings.block.unit"],
    );
}

#[test]
fn only_a_unit_call_stands_alone() {
    accepts(
        "fn noop(value: Int) -> Unit {\n  let kept = value;\n}\n\nfn run(value: Int) -> Int {\n  noop(value);\n  return value;\n}\n",
    );
    rejects(
        "fn double(value: Int) -> Int {\n  return value + value;\n}\n\nfn run(value: Int) -> Int {\n  double(value);\n  return value;\n}\n",
        &["bindings.block.drop"],
    );
    rejects(
        "fn run(value: Int) -> Int {\n  value + 1i;\n  return value;\n}\n",
        &["bindings.block.drop"],
    );
    accepts(
        "fn double(value: Int) -> Int {\n  return value + value;\n}\n\nfn run(value: Int) -> Int {\n  let _ = double(value);\n  return value;\n}\n",
    );
}

#[test]
fn a_catch_cannot_stand_alone() {
    rejects_with_data(
        "fails MailFailure\nfn send() -> Unit {\n  fail MailFailure.Unreachable;\n}\n\nfn run() -> Unit {\n  catch send();\n}\n",
        &["bindings.block.drop"],
    );
}

#[test]
fn a_match_statement_has_unit_arms() {
    accepts_with_data(
        "fails MailFailure\nfn check(status: Int) -> Unit {\n  match status {\n    200i => (),\n    _ => fail MailFailure.Unreachable,\n  };\n}\n",
    );
    rejects(
        "fn run(status: Int) -> Int {\n  match status {\n    200i => 1i,\n    _ => 2i,\n  };\n  return status;\n}\n",
        &["bindings.block.drop"],
    );
}

#[test]
fn a_block_ending_with_fail_has_type_never() {
    accepts_with_data(
        "type FeeFailure =\n  | Negative { amount: Decimal };\n\nfails FeeFailure\nfn fee(amount: Decimal) -> Decimal {\n  return match amount < 0.0d {\n    true => {\n      fail FeeFailure.Negative { amount };\n    },\n    false => amount,\n  };\n}\n",
    );
}

#[test]
fn match_arms_share_one_type() {
    accepts_with_data(
        "fn label(stage: Stage) -> String {\n  return match stage {\n    Stage.NotDue => \"not due\",\n    Stage.Gentle | Stage.Firm => \"reminded\",\n    Stage.Final { ... } => \"final\",\n  };\n}\n",
    );
    rejects_with_data(
        "fn label(stage: Stage) -> String {\n  return match stage {\n    Stage.NotDue => \"not due\",\n    Stage.Gentle | Stage.Firm => 1i,\n    Stage.Final { ... } => \"final\",\n  };\n}\n",
        &["matching.arm.type"],
    );
}

#[test]
fn a_guard_is_bool() {
    rejects_with_data(
        "fn label(stage: Stage) -> String {\n  return match stage {\n    Stage.Final { sent_on } when sent_on => \"final\",\n    _ => \"other\",\n  };\n}\n",
        &["matching.guard.bool"],
    );
}

#[test]
fn patterns_bind_names_with_the_types_of_their_positions() {
    accepts_with_data(
        "fn sent(stage: Stage, today: Date) -> Bool {\n  return match stage {\n    Stage.Final { sent_on } => sent_on == today,\n    Stage.NotDue | Stage.Gentle | Stage.Firm => false,\n  };\n}\n",
    );
    accepts(
        "fn total(items: Array<Int>, sum: Int) -> Int {\n  return match items {\n    [first, ...rest] => total(rest, sum + first),\n    [] => sum,\n  };\n}\n",
    );
    accepts(
        "fn number(id: String) -> Option<String> {\n  return match id {\n    \"inv_{number}\" => Option.Some { value: number },\n    _ => Option.None,\n  };\n}\n",
    );
    rejects_with_data(
        "fn sent(stage: Stage, today: Date) -> Date {\n  return match stage {\n    Stage.Final { sent_on } => sent_on + 1i,\n    _ => today,\n  };\n}\n",
        &["expressions.arithmetic.same_type"],
    );
}

#[test]
fn or_patterns_bind_one_type_per_name() {
    rejects(
        "type Pair =\n  | Left { value: Int }\n  | Right { value: String };\n\nfn pick(pair: Pair) -> Int {\n  return match pair {\n    Pair.Left { value } | Pair.Right { value } => 1i,\n  };\n}\n",
        &["matching.or.same_names"],
    );
}

#[test]
fn a_pattern_of_another_type_is_rejected() {
    rejects_with_data(
        "fn label(invoice: Invoice) -> String {\n  return match invoice {\n    Stage.NotDue => \"x\",\n    _ => \"y\",\n  };\n}\n",
        &["types.nominal"],
    );
}

#[test]
fn constants_are_typed_from_other_constants() {
    accepts(
        "let base = 3i;\nlet magnitude = Int.abs(base);\n\nfn read() -> Int {\n  return magnitude;\n}\n",
    );
    rejects(
        "let base = 3i;\nlet text = base + \"x\";\n",
        &["expressions.arithmetic.same_type"],
    );
}

#[test]
fn a_let_pattern_must_match_every_value() {
    accepts_with_data(
        "fn total(invoice: Invoice) -> Decimal {\n  let Invoice { amount, ... } = invoice;\n  return amount;\n}\n",
    );
    accepts(
        "fn same(items: Array<Int>) -> Array<Int> {\n  let [...all] = items;\n  return all;\n}\n",
    );
    rejects(
        "fn first_amount(amounts: Array<Decimal>) -> Decimal {\n  let Option.Some { value } = Array.get(amounts, 0i);\n  return value;\n}\n",
        &["bindings.let.pattern"],
    );
    rejects_with_data(
        "fn sent_on(stage: Stage) -> Date {\n  let Stage.Final { sent_on } = stage;\n  return sent_on;\n}\n",
        &["bindings.let.pattern"],
    );
    rejects(
        "fn head(items: Array<Int>) -> Int {\n  let [first, ...rest] = items;\n  return first;\n}\n",
        &["bindings.let.pattern"],
    );
}
