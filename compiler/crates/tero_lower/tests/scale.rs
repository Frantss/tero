mod support;

use std::time::Instant;
use support::*;

fn int(value: usize) -> String {
    let digits = value.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    format!("{grouped}i")
}

fn main_with(body: &str) -> String {
    format!(
        "fn add(a: Int, b: Int) -> Int {{\n  return a + b;\n}}\n\nfn main() -> ExitCode {{\n{body}\n  return ExitCode.Failure {{ code: result }};\n}}\n"
    )
}

fn shape(name: &str, n: usize) -> String {
    match name {
        "pipe" => {
            let mut text = String::from("  let result = 1i");
            for _ in 0..n {
                text.push_str(" |> add(%, 1i)");
            }
            text.push(';');
            main_with(&text)
        }
        "statements" => {
            let mut text = String::from("  let v0 = 1i;\n");
            for i in 1..n {
                text.push_str(&format!("  let v{i} = add(v{}, 1i);\n", i - 1));
            }
            text.push_str(&format!("  let result = v{};", n - 1));
            main_with(&text)
        }
        "array" => {
            let items: Vec<String> = (0..n).map(int).collect();
            main_with(&format!(
                "  let items = [{}];\n  let result = Array.length(items);",
                items.join(", ")
            ))
        }
        "match" => {
            let mut arms = String::new();
            for i in 0..n {
                arms.push_str(&format!("    {} => {},\n", int(i), int(i + 1)));
            }
            main_with(&format!(
                "  let result = match add(1i, 2i) {{\n{arms}    _ => 0i,\n  }};"
            ))
        }
        "parts" => {
            let mut text = String::from("  let word = \"a\";\n  let text = \"");
            for _ in 0..n {
                text.push_str("{word},");
            }
            text.push_str("\";\n  let result = String.length(text);");
            main_with(&text)
        }
        _ => unreachable!(),
    }
}

fn lowering_seconds(name: &str, n: usize) -> f64 {
    let fixture = fixture(&shape(name, n));
    (0..5)
        .map(|_| {
            let start = Instant::now();
            fixture.lower().expect("the program lowers");
            start.elapsed().as_secs_f64()
        })
        .fold(f64::MAX, f64::min)
}

#[test]
fn lowering_and_validating_a_long_flat_shape_takes_time_in_proportion_to_its_length() {
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(|| {
            for (name, small, large) in [
                ("pipe", 2_000, 16_000),
                ("statements", 2_000, 16_000),
                ("array", 8_000, 64_000),
                ("parts", 8_000, 64_000),
                ("match", 500, 4_000),
            ] {
                let growth = (large / small) as f64;
                let ratio = lowering_seconds(name, large) / lowering_seconds(name, small);
                assert!(
                    ratio < growth * 2.5,
                    "{name}: {large} items took {ratio:.1} times as long as {small}; a length-proportional pass takes about {growth}, a quadratic one about {}",
                    growth * growth
                );
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
