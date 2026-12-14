mod support;

use support::*;

const SOURCE: &str = "from \"@tero/host\" import { Clock };

needs Tasks
fn run_all(items: Array<Int>) -> Array<Int> {
  return Tasks.all(items, 2i, (n) => n + 1i);
}

needs Tasks
fn race(items: Array<Int>) -> Result<Int, Array<String>> {
  return Tasks.first(items, 2i, (n) => Result.Ok { value: n });
}

needs Clock, Tasks
fails TimedOut
fn timed() -> Int {
  return try Tasks.within(Duration.seconds(1i), () => 7i);
}

fn main() -> ExitCode {
  return ExitCode.Success;
}
";

fn core() -> String {
    let mut project = read_program("hello");
    project.insert("app/main.tero", SOURCE);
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
    tero_core::print_program(compilation.core.as_ref().expect("a lowered program"))
}

#[test]
fn the_operations_of_tasks_are_host_slots_with_the_clock_as_implicit_evidence() {
    let core = core();
    assert!(core.contains("c0 Tasks host Tasks"), "{core}");
    assert!(core.contains("slot 0 all<Int, Int>"), "{core}");
    assert!(core.contains("slot 1 first<Int, Int, String>"), "{core}");
    assert!(core.contains("slot 2 within<Int>"), "{core}");
    assert!(core.contains("fails TimedOut implicit [c1]"), "{core}");
}

#[test]
fn a_call_to_a_task_operation_waits_and_so_does_its_caller() {
    let core = core();
    for operation in ["c0.0", "c0.1", "c0.2"] {
        let call = core
            .lines()
            .find(|line| line.contains(&format!("call operation {operation} ")))
            .unwrap_or_else(|| panic!("no call of {operation}\n{core}"));
        assert!(call.contains(" suspends"), "{call}");
    }
    for function in ["run_all", "race", "timed"] {
        let header = core
            .lines()
            .position(|line| line.starts_with("fn ") && line.contains(&format!(" {function}(")))
            .unwrap_or_else(|| panic!("no function {function}"));
        let kind = core.lines().nth(header + 1).unwrap();
        assert!(kind.contains("suspends true"), "{function}: {kind}");
    }
}

#[test]
fn the_limit_and_the_clock_name_their_defects_on_the_call() {
    let core = core();
    let all = core
        .lines()
        .find(|line| line.contains("call operation c0.0 "))
        .unwrap();
    assert!(all.contains("tasks.limit.below_one"), "{all}");
    let within = core
        .lines()
        .find(|line| line.contains("call operation c0.2 "))
        .unwrap();
    assert!(within.contains("host.clock.exact_duration"), "{within}");
    assert!(within.contains("evidence ["), "{within}");
}
