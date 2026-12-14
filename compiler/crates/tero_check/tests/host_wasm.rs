mod app;

use app::*;

const CLOCK: &str = "from \"@tero/host\" import { Clock, Console, native_clock, native_console };

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  Clock.wait(Duration.milliseconds(40i));
  Console.print(\"awake\");
  return ExitCode.Success;
}
";

const TASKS: &str = "from \"@tero/host\" import { Console, native_console, native_tasks };

fn main() -> ExitCode {
  with native_console();
  with native_tasks();
  let doubled = Tasks.all([1i, 2i], 2i, (n) => n * 2i);
  let count = Array.length(doubled);
  Console.print(\"{count}\");
  return ExitCode.Success;
}
";

#[test]
fn the_console_handler_is_accepted_in_main() {
    accepted(&console_program("", "Console.print(\"hello\");"));
}

#[test]
#[ignore = "enable when the language owner decides [host.wasm] for Clock"]
fn clock_is_accepted_when_the_wasm_host_provides_it() {
    lowers(CLOCK);
}

#[test]
#[ignore = "enable when the language owner decides [host.wasm] for Clock"]
fn clock_is_rejected_when_the_wasm_host_does_not_provide_it() {
    rejected(CLOCK, &["[host.wasm] undecided"]);
}

#[test]
#[ignore = "enable when the language owner decides [host.wasm] for Tasks"]
fn tasks_is_accepted_when_the_wasm_host_provides_it() {
    lowers(TASKS);
}

#[test]
#[ignore = "enable when the language owner decides [host.wasm] for Tasks"]
fn tasks_is_rejected_when_the_wasm_host_does_not_provide_it() {
    rejected(TASKS, &["[host.wasm] undecided"]);
}
