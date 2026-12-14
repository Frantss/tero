use tero_types::TypedProgram;

use super::oracle::{Fixture, expect, expect_app};

const COMPLETE: &str = "[capabilities.needs.complete]";
const USED: &str = "[capabilities.needs.used]";
const HANDLER_NEEDS: &str = "[capabilities.with.handler_needs]";
const FUNCTION_EFFECTS: &str = "[expressions.function.effects]";
const PLACEMENT: &str = "[capabilities.with.placement] undecided";
const MIXED: &str = "[capabilities.tag.mixed] undecided";
const NOT_SELF: &str = "[capabilities.handler.not_self]";

#[test]
fn a_program_that_installs_the_console_and_prints_breaks_nothing() {
    let source = r#"
from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  Console.print("Hello, Tero");
  return ExitCode.Success;
}
"#;
    expect(super::oracle::analyse(&[("app/main.tero", source)]), &[]);
}

#[test]
fn a_body_lists_the_capabilities_it_uses() {
    expect_app(
        "needs Journal\nfn note() -> Unit {\n  Journal.write(\"x\");\n}",
        &[],
    );
}

#[test]
fn a_missing_capability_is_reported_at_the_call() {
    expect_app(
        "fn note() -> Unit {\n  Journal.write(\"x\");\n}",
        &[(COMPLETE, "Journal.write(\"x\")")],
    );
}

#[test]
fn a_capability_that_is_listed_and_unused_is_reported_at_the_line() {
    expect_app(
        "needs Journal\nfn quiet() -> Unit {\n  let _ = ();\n}",
        &[(USED, "Journal")],
    );
}

#[test]
fn a_called_function_passes_its_needs_to_the_caller() {
    expect_app(
        "fn note() -> Unit {\n  log(\"x\");\n}",
        &[(COMPLETE, "log(\"x\")")],
    );
    expect_app("needs Journal\nfn note() -> Unit {\n  log(\"x\");\n}", &[]);
}

#[test]
fn a_capability_is_reported_once_for_all_its_uses() {
    expect_app(
        "fn note() -> Unit {\n  Journal.write(\"a\");\n  Journal.write(\"b\");\n}",
        &[(COMPLETE, "Journal.write(\"a\")")],
    );
}

#[test]
fn a_with_statement_provides_the_capability_for_the_rest_of_the_block() {
    expect_app(
        "fn note() -> Unit {\n  with memory_journal();\n  Journal.write(\"x\");\n}",
        &[],
    );
}

#[test]
fn listing_a_capability_that_a_with_provides_is_reported() {
    expect_app(
        "needs Journal\nfn note() -> Unit {\n  with memory_journal();\n  Journal.write(\"x\");\n}",
        &[(USED, "Journal")],
    );
}

#[test]
fn a_with_statement_provides_nothing_before_it() {
    expect_app(
        "fn note() -> Unit {\n  Journal.write(\"x\");\n  with memory_journal();\n}",
        &[(COMPLETE, "Journal.write(\"x\")")],
    );
}

#[test]
fn a_with_block_provides_the_capability_only_inside_the_block() {
    expect_app(
        "fn note() -> Unit {\n  with memory_journal() {\n    Journal.write(\"a\");\n  };\n  Journal.write(\"b\");\n}",
        &[(COMPLETE, "Journal.write(\"b\")")],
    );
}

#[test]
fn a_called_function_inside_a_region_uses_the_handler_of_the_region() {
    expect_app(
        "fn note() -> Unit {\n  with memory_journal();\n  log(\"x\");\n}",
        &[],
    );
}

#[test]
fn an_inner_with_for_a_capability_shadows_the_outer_one() {
    expect_app(
        "fn note() -> Unit {\n  with memory_journal();\n  with memory_journal() {\n    Journal.write(\"x\");\n  };\n  Journal.write(\"y\");\n}",
        &[],
    );
}

#[test]
fn the_needs_of_a_handler_are_used_where_the_with_is_written() {
    let handler = "needs Journal\nhandler logging_mailer() -> Mailer {\n  send(text) {\n    Journal.write(text);\n  }\n}\n";
    expect_app(
        &format!("{handler}fn install() -> Unit {{\n  with logging_mailer();\n}}"),
        &[(HANDLER_NEEDS, "with logging_mailer()")],
    );
    expect_app(
        &format!("{handler}needs Journal\nfn install() -> Unit {{\n  with logging_mailer();\n}}"),
        &[],
    );
    expect_app(
        &format!(
            "{handler}fn install() -> Unit {{\n  with memory_journal();\n  with logging_mailer();\n}}"
        ),
        &[],
    );
}

#[test]
fn a_handler_lists_what_its_operations_use() {
    expect_app(
        "handler logging_mailer() -> Mailer {\n  send(text) {\n    Journal.write(text);\n  }\n}",
        &[("[capabilities.handler.needs]", "Journal.write(text)")],
    );
}

#[test]
fn a_handler_must_not_need_the_capability_it_implements() {
    expect_app(
        "needs Journal\nhandler wrapped_journal() -> Journal {\n  write(text) {\n    Journal.write(text);\n  }\n}",
        &[(NOT_SELF, "Journal")],
    );
    expect_app(
        "handler wrapped_journal() -> Journal {\n  write(text) {\n    Journal.write(text);\n  }\n}",
        &[(NOT_SELF, "Journal.write(text)")],
    );
}

#[test]
fn a_handler_group_lists_what_its_handlers_need_that_it_does_not_provide() {
    let handler = "needs Journal\nhandler logging_cache() -> Cache {\n  get(key) {\n    Journal.write(key);\n    return 0i;\n  }\n}\n";
    expect_app(
        &format!(
            "{handler}handler world() {{\n  with memory_journal();\n  with logging_cache();\n}}"
        ),
        &[],
    );
    expect_app(
        &format!(
            "{handler}handler world() {{\n  with logging_cache();\n  with memory_journal();\n}}"
        ),
        &[("[capabilities.group.needs]", "with logging_cache()")],
    );
    expect_app(
        &format!(
            "{handler}needs Journal\nhandler world() {{\n  with memory_journal();\n  with logging_cache();\n}}"
        ),
        &[(USED, "Journal")],
    );
}

#[test]
fn a_group_provides_every_handler_it_installs() {
    expect_app(
        "handler world() {\n  with memory_journal();\n  with memory_cache();\n}\nfn note() -> Int {\n  with world();\n  Journal.write(\"x\");\n  return Cache.get(\"y\");\n}",
        &[],
    );
}

#[test]
fn a_tagged_capability_is_listed_and_provided_per_tag() {
    expect_app(
        "needs Db<Primary>\nfn read() -> Unit {\n  with memory_db() for Db<Primary>;\n}",
        &[(USED, "Db<Primary>")],
    );
    expect_app(
        "fails StoreFailure\nfn read() -> Unit {\n  with memory_db() for Db<Primary>;\n  let _ = try Db<Primary>.find(1i);\n}",
        &[],
    );
    expect_app(
        "needs Db<Primary>\nfails StoreFailure\nfn read() -> Int {\n  return try Db<Replica>.find(1i);\n}",
        &[(COMPLETE, "Db<Replica>.find(1i)"), (USED, "Db<Primary>")],
    );
}

#[test]
fn a_body_that_needs_a_capability_with_and_without_a_tag_is_undecided() {
    expect_app(
        "needs Cache, Cache<Primary>\nfn read() -> Int {\n  return Cache.get(\"x\") + Cache<Primary>.get(\"y\");\n}",
        &[(MIXED, "Cache<Primary>")],
    );
}

#[test]
fn a_function_value_charges_its_capabilities_to_the_body_that_writes_it() {
    expect_app(
        "fn build() -> Unit {\n  let note = () => Journal.write(\"x\");\n}",
        &[(FUNCTION_EFFECTS, "Journal.write(\"x\")")],
    );
    expect_app(
        "needs Journal\nfn build() -> Unit {\n  let note = () => Journal.write(\"x\");\n}",
        &[],
    );
    expect_app(
        "fn build() -> Unit {\n  with memory_journal();\n  let note = () => Journal.write(\"x\");\n}",
        &[],
    );
}

#[test]
fn a_function_value_uses_the_handlers_of_the_place_where_it_is_written() {
    expect_app(
        "fn build() -> Unit {\n  let note = () => Journal.write(\"x\");\n  with memory_journal();\n}",
        &[(FUNCTION_EFFECTS, "Journal.write(\"x\")")],
    );
}

#[test]
fn the_facts_of_a_body_and_of_each_function_value_are_recorded() {
    let text = format!(
        "{}\nneeds Journal, Cache\nfn build() -> Unit {{\n  let note = () => Journal.write(\"x\");\n  let read = () => {{\n    let inner = () => Cache.get(\"k\");\n    return inner();\n  }};\n}}\n{}",
        super::oracle::WORLD,
        super::oracle::MAIN
    );
    let mut fixture = Fixture::new(&[("app/main.tero", &text)]);
    fixture.run(&[super::check]);
    let typed: &TypedProgram = &fixture.typed;
    let build = fixture
        .resolved
        .defs
        .iter()
        .find(|def| def.name == "build")
        .expect("build is defined")
        .id;
    let journal = fixture
        .resolved
        .defs
        .iter()
        .find(|def| def.name == "Journal")
        .unwrap()
        .id;
    let cache = fixture
        .resolved
        .defs
        .iter()
        .find(|def| def.name == "Cache")
        .unwrap()
        .id;
    let uses = &typed.bodies[&build].uses;
    assert_eq!(uses.len(), 2);
    assert!(uses.iter().any(|cap| cap.capability == journal));
    assert!(uses.iter().any(|cap| cap.capability == cache));
    let mut sizes: Vec<usize> = typed
        .function_values
        .values()
        .map(|facts| facts.uses.len())
        .collect();
    sizes.retain(|size| *size > 0);
    sizes.sort();
    assert_eq!(sizes, vec![1, 1, 1]);
}

#[test]
fn with_in_a_match_arm_a_function_value_or_handler_setup_is_undecided() {
    expect_app(
        "fn pick(flag: Bool) -> Unit {\n  match flag {\n    true => {\n      with memory_journal();\n    },\n    false => (),\n  };\n}",
        &[(PLACEMENT, "with memory_journal()")],
    );
    expect_app(
        "fn build() -> Unit {\n  let run = () => {\n    with memory_journal();\n  };\n}",
        &[(PLACEMENT, "with memory_journal()")],
    );
    expect_app(
        "handler pinned() -> Cache {\n  let value = with memory_journal() {\n    return 0i;\n  };\n  get(key) {\n    let _ = key;\n    return value;\n  }\n}",
        &[(PLACEMENT, "with memory_journal()")],
    );
}

#[test]
fn with_in_ordinary_blocks_is_accepted() {
    expect_app(
        "fn build() -> Int {\n  let value = {\n    with memory_cache();\n    return Cache.get(\"k\");\n  };\n  return value;\n}",
        &[],
    );
}

#[test]
fn nothing_is_reported_about_calls_and_handlers_the_type_checker_left_out() {
    let source = "needs Journal\nfn quiet() -> Unit {\n  log(\"x\");\n}\n\nneeds Journal\nfn note() -> Unit {\n  with memory_journal();\n  log(\"x\");\n}";
    let text = format!(
        "{}\n{source}\n{}",
        super::oracle::WORLD,
        super::oracle::MAIN
    );
    let mut fixture = Fixture::new(&[("app/main.tero", &text)]);
    fixture.typed.calls.clear();
    fixture.typed.withs.clear();
    expect(fixture.run(&[super::check]), &[]);
}
