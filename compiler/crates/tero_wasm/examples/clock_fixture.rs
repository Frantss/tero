#[path = "../tests/support/clock.rs"]
mod sample;
use std::fs;
use std::path::Path;

const FAKE: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console };

fails TemporalFailure
fn main() -> ExitCode {
  with native_console();
  with native_clock();
  let zone = try TimeZone.from("+01:30");
  let start = Clock.instant();
  Clock.wait(Duration.nanoseconds(9i));
  let date = Clock.date(zone);
  let time = Clock.time(zone);
  let stamp = Clock.date_time(zone);
  let zoned = Clock.zoned_date_time(zone);
  Console.print("{start} {date} {time} {stamp} {zoned}");
  Clock.wait(Duration.microseconds(2i));
  let finish = Clock.instant();
  Console.print("{finish}");
  return ExitCode.Success;
}
"#;
const WAIT: &str = r#"from "@tero/host" import { Clock, Console, native_clock, native_console };

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  Console.print("waiting");
  Clock.wait(Duration.DURATION);
  Console.print("awake");
  return ExitCode.Success;
}
"#;

fn main() -> std::io::Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/clock");
    fs::create_dir_all(&dir)?;
    for (name, source) in [
        ("fake", FAKE.to_owned()),
        ("short", WAIT.replace("DURATION", "milliseconds(40i)")),
        ("long", WAIT.replace("DURATION", "hours(1i)")),
    ] {
        fs::write(dir.join(format!("{name}.wasm")), sample::fixture(&source))?;
    }
    Ok(())
}
