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
fn clock_is_accepted_when_the_wasm_host_provides_it() {
    lowers(CLOCK);
}

#[test]
fn tasks_is_accepted_when_the_wasm_host_provides_it() {
    lowers(TASKS);
}

#[test]
fn every_other_host_handler_is_rejected_for_a_wasm_host() {
    for handler in [
        "native_fs",
        "native_http",
        "native_net",
        "native_env",
        "native_args",
        "native_random",
    ] {
        let source = format!(
            "from \"@tero/host\" import {{ {handler} }};\n\nfn main() -> ExitCode {{\n  with {handler}();\n  return ExitCode.Success;\n}}\n"
        );
        rejected(&source, &["[capabilities.with.unused]", "[host.wasm]"]);
    }
}
