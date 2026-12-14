#![allow(dead_code)]

use super::app::*;

pub const HEAD: &str = "from \"@tero/host\" import { Clock };

type TurnstileEvent =
  | Coin
  | Push;

type TurnstileContext = {
  passes: Int,
};

type LampEvent =
  | Toggle;

type Refusal =
  | NotNow
  | NotEver;

";

pub const TURNSTILE: &str =
    "machine Turnstile() -> Machine<TurnstileContext, TurnstileEvent, Never> {
  initial {
    return TurnstileContext { passes: 0i };
  }

  start state Locked {
    on TurnstileEvent.Coin => Unlocked;
    on TurnstileEvent.Push => stay;
  }

  state Unlocked {
    on TurnstileEvent.Coin => stay;
    on TurnstileEvent.Push => Locked set { passes: context.passes + 1i };
  }
}

";

pub fn program(machines: &str, functions: &str) -> String {
    format!(
        "{HEAD}{machines}{functions}\nfn main() -> ExitCode {{\n  return ExitCode.Success;\n}}\n"
    )
}

pub fn lamp(body: &str) -> String {
    format!(
        "needs Clock\nmachine Lamp() -> Machine<Unit, LampEvent, Refusal> {{\n  start state Boot {{\n    after Duration.seconds(1i) => Lit;\n    on LampEvent.Toggle => Dark;\n  }}\n\n  state Dark {{\n{body}  }}\n\n  state Lit {{\n    on LampEvent.Toggle => Dark;\n  }}\n}}\n\n"
    )
}

pub fn rejects_lamp(body: &str, expected: &[&str]) {
    rejected(&program(&lamp(body), ""), expected);
}
