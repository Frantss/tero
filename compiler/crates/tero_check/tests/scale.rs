mod app;

use app::*;
use tero_check::work_counters;
use tero_driver::Stop;

fn int(value: usize) -> String {
    format!("{}i", digits(value))
}

fn digits(value: usize) -> String {
    let text = value.to_string();
    let mut grouped = String::new();
    for (index, digit) in text.chars().enumerate() {
        if index > 0 && (text.len() - index).is_multiple_of(3) {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    grouped
}

const RUN: &str = "fn run<T>(_: (T) => Int, last: Int) -> Int {\n  return last;\n}\n\n";

fn main_with(declarations: &str, statements: &str) -> String {
    pure_program(declarations, statements)
}

fn shape(name: &str, n: usize) -> String {
    match name {
        "arms" => {
            let arms: String = (0..n)
                .map(|i| format!("    {} => () => {},\n", int(i), int(i)))
                .collect();
            main_with(
                "",
                &format!(
                    "let _ = Array.append(Array.empty(), match {}  {{\n{arms}    _ => () => 0i,\n  }},);",
                    int(n)
                ),
            )
        }
        "nesting" => {
            let open: String = (0..n).map(|_| "match true { _ => ".to_string()).collect();
            let close = " }".repeat(n);
            main_with(
                "",
                &format!("let _ = Array.append(Array.empty(), {open}() => 1i{close});"),
            )
        }
        "stored_lambdas" => main_with(
            "",
            &format!(
                "let _ = Array.append(Array.empty(), {}1i);",
                "() => ".repeat(n)
            ),
        ),
        "returned_callbacks" => {
            let nested = "run(() => ".repeat(n);
            let close = ")".repeat(n);
            main_with(
                "fn run<T>(make: () => T) -> T {\n  return make();\n}\n\n",
                &format!("let _ = [{nested}() => 1i{close}];"),
            )
        }
        "mapped_results" => {
            let arms: String = (0..n)
                .map(|i| format!("    {} => () => {},\n", int(i), int(i)))
                .collect();
            let maps = "  let _ = Array.map([1i], make);\n".repeat(n);
            main_with(
                "",
                &format!(
                    "let make = (item) => match item + 1i {{\n{arms}    _ => () => item,\n  }};\n{maps}"
                ),
            )
        }
        "guards" => {
            let arms: String = (0..n)
                .map(|i| format!("    x when big(x) => {},\n", int(i)))
                .collect();
            main_with(
                "",
                &format!(
                    "let big = (n) => n > 3i;\n  let _ = match 5i {{\n{arms}    _ => 0i,\n  }};"
                ),
            )
        }
        "explicit_functions" => {
            let lets: String = (0..n)
                .map(|i| format!("  let _ = run<Int>((_) => {}, 1i);\n", int(i)))
                .collect();
            main_with(RUN, &lets)
        }
        "explicit_nesting" => {
            let open: String = (0..n).map(|_| "run<Int>((_) => ".to_string()).collect();
            let close: String = (0..n).map(|_| ", 1i)".to_string()).collect();
            main_with(RUN, &format!("let _ = {open}0i{close};"))
        }
        "explicit_sites" => {
            let lets: String = (0..n)
                .map(|i| {
                    format!("  let v{i} = Array.empty<Int>();\n  let _ = Array.length(v{i});\n")
                })
                .collect();
            main_with("", &lets)
        }
        "statements" => {
            let lets: String = (0..n)
                .map(|i| format!("  let v{i} = match true {{ _ => () => {} }};\n  let _ = Array.append(Array.empty(), v{i});\n", int(i)))
                .collect();
            main_with("", &lets)
        }
        "tasks" => {
            let functions: String = (0..n)
                .map(|i| {
                    format!(
                        "needs Tasks\nfn run_{i}(items: Array<Int>) -> Array<Int> {{\n  return Tasks.all(items, 2i, (n) => n + 1i);\n}}\n\n"
                    )
                })
                .collect();
            main_with(&functions, "")
        }
        "machine_states" => {
            let states: String = (0..n)
                .map(|i| {
                    format!(
                        "  state S{i} {{\n    on LampEvent.Toggle => S{};\n  }}\n\n",
                        (i + 1) % n
                    )
                })
                .collect();
            main_with(
                &format!(
                    "type LampEvent =\n  | Toggle;\n\nmachine Many() -> Machine<Unit, LampEvent, Never> {{\n  start state Start {{\n    on LampEvent.Toggle => S0;\n  }}\n\n{states}}}\n"
                ),
                "",
            )
        }
        "machine_events" => {
            let variants: String = (0..n).map(|i| format!("  | E{i}\n")).collect();
            let lines: String = (0..n)
                .map(|i| format!("    on Event.E{i} => stay;\n"))
                .collect();
            main_with(
                &format!(
                    "type Event =\n{variants};\n\nmachine Wide() -> Machine<Unit, Event, Never> {{\n  start state Only {{\n{lines}  }}\n}}\n"
                ),
                "",
            )
        }
        "machine_sends" => {
            let sends: String = (0..n)
                .map(|_| "  try Lamp.send(lamp, LampEvent.Toggle);\n".to_string())
                .collect();
            main_with(
                &format!(
                    "type LampEvent =\n  | Toggle;\n\nmachine Lamp() -> Machine<Unit, LampEvent, Never> {{\n  start state Only {{\n    on LampEvent.Toggle => stay;\n  }}\n}}\n\nneeds Lamp\nfails MachineEnded\nfn flicker(lamp: Address<Lamp>) -> Unit {{\n{sends}}}\n"
                ),
                "",
            )
        }
        "within" => {
            let lets: String = (0..n)
                .map(|_| {
                    "  let _ = catch Tasks.within(Duration.seconds(1i), () => 7i);\n".to_string()
                })
                .collect();
            main_with(
                &format!(
                    "from \"@tero/host\" import {{ Clock }};\n\nneeds Clock, Tasks\nfn waits() -> Unit {{\n{lets}}}\n"
                ),
                "",
            )
        }
        "literals" => {
            let items: Vec<String> = (0..n).map(|i| format!("{}.5d", digits(i))).collect();
            main_with("", &format!("let _ = #[{}];", items.join(", ")))
        }
        "obligations" => {
            let mut declarations =
                String::from("fn f0<T>(x: T) -> Unit {\n  let _ = NonZero.from(x);\n}\n\n");
            for i in 1..n {
                declarations.push_str(&format!(
                    "fn f{i}<T>(x: T) -> Unit {{\n  f{}(x);\n}}\n\n",
                    i - 1
                ));
            }
            main_with(&declarations, &format!("f{}(1i);", n - 1))
        }
        "records" => {
            let mut declarations = String::new();
            for i in 0..n - 1 {
                declarations.push_str(&format!(
                    "type R{i} = {{\n  next: () => R{},\n}};\n\n",
                    i + 1
                ));
            }
            declarations.push_str(&format!("type R{} = {{\n  value: Int,\n}};\n", n - 1));
            main_with(&declarations, "")
        }
        _ => unreachable!(),
    }
}

fn baseline() -> [usize; 8] {
    work_counters::take();
    compile_app(&pure_program("", ""), Stop::AfterCheck);
    work_counters::take()
}

fn measure(name: &str, n: usize) -> [usize; 8] {
    let base = baseline();
    let source = shape(name, n);
    work_counters::take();
    let outcome = compile_app(&source, Stop::AfterCheck);
    let mut counts = work_counters::take();
    for (count, library) in counts.iter_mut().zip(base) {
        *count = count.saturating_sub(library);
    }
    assert!(
        outcome.findings.is_empty() && outcome.checked,
        "{name} {n}: {:?}\n{}",
        outcome.findings,
        outcome.rendered.chars().take(400).collect::<String>()
    );
    eprintln!("{name} {n} {counts:?}");
    counts
}

#[test]
fn the_checks_grow_linearly_with_the_program() {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(|| {
            for (name, index) in [
                ("arms", 0),
                ("mapped_results", 0),
                ("guards", 1),
                ("statements", 0),
                ("tasks", 0),
                ("machine_states", 5),
                ("machine_events", 5),
                ("machine_sends", 0),
                ("within", 0),
                ("literals", 2),
                ("obligations", 3),
                ("records", 4),
                ("explicit_sites", 6),
                ("explicit_functions", 6),
            ] {
                let before = measure(name, 250)[index];
                let after = measure(name, 1000)[index];
                assert!(
                    before >= 250 && after > before && after <= 6 * before,
                    "{name} {}: {before} -> {after}",
                    work_counters::NAMES[index]
                );
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn nested_function_values_that_take_written_type_arguments_are_read_once() {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(|| {
            let before = measure("explicit_nesting", 8)[6];
            let after = measure("explicit_nesting", 16)[6];
            assert!(
                before >= 8 && after > before && after <= 3 * before,
                "explicit_nesting: {before} -> {after}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn the_escape_walk_grows_linearly_with_the_nesting() {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(|| {
            for (name, depth) in [("nesting", 8), ("returned_callbacks", 6)] {
                let before = measure(name, depth)[0];
                let after = measure(name, 4 * depth)[0];
                assert!(
                    before >= 8 && after > before && after <= 6 * before,
                    "{name}: {before} -> {after}"
                );
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn the_types_of_nested_function_values_are_resolved_once_per_node() {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(|| {
            let before = measure("stored_lambdas", 8)[7];
            let after = measure("stored_lambdas", 32)[7];
            assert!(
                before >= 8 && after > before && after <= 4 * before,
                "stored_lambdas: {before} -> {after}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn the_reachability_walk_of_a_chain_of_states_grows_linearly() {
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(|| {
            let machines = |n: usize| measure("machine_states", n)[5];
            let (small, middle, large) = (machines(1_000), machines(2_000), machines(10_000));
            assert_eq!(
                large - small,
                9 * (middle - small),
                "[machines.state.unreachable] {small} {middle} {large}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
