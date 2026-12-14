#[path = "../tests/support/clock.rs"]
mod sample;
use std::io::Write;
fn main() {
    let source = std::io::read_to_string(std::io::stdin()).unwrap();
    std::io::stdout()
        .write_all(&sample::fixture(&source))
        .unwrap();
}
