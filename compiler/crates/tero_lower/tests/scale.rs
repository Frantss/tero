mod support;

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
        "live_arms" => {
            let defs: String = (0..n).map(|i| format!("let v{i} = 1i;\n")).collect();
            let arms: String = (0..n).map(|i| format!("{} => v{i},\n", int(i))).collect();
            let suffix = (0..n)
                .map(|i| format!("v{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            main_with(&format!(
                "{defs}let picked = match add(1i, 2i) {{ {arms} _ => 0i, }};\nlet result = picked + Array.length([{suffix}]);"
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
        "pattern" => {
            let items = (0..n).map(int).collect::<Vec<_>>().join(", ");
            format!(
                "fn pick(x: Array<Int>) -> Int {{ return match x {{ [{items}] => 1i, _ => 0i }}; }}\nfn main() -> ExitCode {{ return ExitCode.Failure {{ code: pick([1i]) }}; }}"
            )
        }
        "guards" => {
            let arms: String = (0..n)
                .map(|i| format!("_ when x == {} => 1i,\n", int(i)))
                .collect();
            format!(
                "fn pick(x: Int) -> Int {{ return match x {{ {arms} _ => 0i, }}; }}\nfn main() -> ExitCode {{ return ExitCode.Failure {{ code: pick(1i) }}; }}"
            )
        }
        "fields" | "arguments" => {
            let defs = (0..n)
                .map(|i| format!("x{i}: Int"))
                .collect::<Vec<_>>()
                .join(", ");
            let last = n - 1;
            if name == "fields" {
                let values = (0..n)
                    .map(|i| format!("x{i}: 1i"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "type Wide = {{ {defs} }};\nfn main() -> ExitCode {{ let rec = Wide {{ {values} }}; return ExitCode.Failure {{ code: rec.x{last} }}; }}"
                )
            } else {
                let values = vec!["1i"; n].join(", ");
                format!(
                    "fn pick({defs}) -> Int {{ return x{last}; }}\nfn main() -> ExitCode {{ return ExitCode.Failure {{ code: pick({values}) }}; }}"
                )
            }
        }
        "function_arguments" => {
            let calls: String = (0..n).map(|_| "ignore(() => 1i);\n".to_string()).collect();
            format!(
                "fn ignore<T>(x: T) -> Unit {{ let _ = x; }}\nfn main() -> ExitCode {{\n{calls}return ExitCode.Failure {{ code: 1i }};\n}}"
            )
        }
        "function_type_parameters" => {
            let params = (0..n)
                .map(|i| format!("T{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            let defs = (0..n)
                .map(|i| format!("x{i}: T{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            let values = vec!["() => 1i"; n].join(", ");
            format!(
                "fn pick<{params}>({defs}) -> Int {{ return 1i; }}\nfn main() -> ExitCode {{ return ExitCode.Failure {{ code: pick({values}) }}; }}"
            )
        }
        "captures" => {
            let defs: String = (0..n)
                .map(|i| format!("let x{i} = add(1i, 2i);\n"))
                .collect();
            let values = (0..n)
                .map(|i| format!("x{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            main_with(&format!(
                "{defs}let f = () => Array.length([{values}]); let result = f();"
            ))
        }
        "scopes" => main_with(&format!(
            "let result = {}1i{};",
            (0..n)
                .map(|i| format!("{{ let v{i} = "))
                .collect::<String>(),
            (0..n)
                .rev()
                .map(|i| format!("; return v{i}; }}"))
                .collect::<String>()
        )),
        "rotate" => {
            let params = (0..n)
                .map(|i| format!("a{i}: Array<Int>"))
                .collect::<Vec<_>>()
                .join(", ");
            let args = (1..n).map(|i| format!("a{i}, ")).collect::<String>();
            let start = vec!["[1i]"; n].join(", ");
            format!(
                "fn rotate({params}, n: Int) -> Int {{ return match n >= 1i {{ true => Array.length(a0), false => rotate({args}[...a0, n], n + 1i) }}; }}\nfn main() -> ExitCode {{ return ExitCode.Failure {{code: rotate({start}, 0i)}}; }}"
            )
        }
        "suffixes" => {
            let defs: String = (0..n)
                .map(|i| format!("let a{i} = \"number {{x}}\";\n"))
                .collect();
            let parts: String = (0..n).map(|i| format!("{{a{i}}}")).collect();
            main_with(&format!(
                "let x = 1i;\n{defs}let text = \"{parts}z\"; let result = String.length(text);"
            ))
        }
        "variants" => {
            let variants: String = (0..n).map(|i| format!("| V{i} ")).collect();
            let arms: String = (0..n).map(|i| format!("Tag.V{i} => 1i,\n")).collect();
            format!(
                "type Tag = {variants};\nfn pick(x: Tag) -> Int {{return match x {{ {arms} }};}}\nfn main() -> ExitCode {{return ExitCode.Failure {{ code: pick(Tag.V0) }};}}"
            )
        }
        _ => unreachable!(),
    }
}

fn measure(name: &str, n: usize) -> [usize; 2] {
    let input = fixture(&shape(name, n));
    tero_core::work::take();
    input.lower().expect("the program lowers");
    let counts = tero_core::work::take();
    eprintln!("{name} {n} {counts:?}");
    counts
}

#[test]
fn ownership_work_scales_with_the_program() {
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| {
            for name in [
                "array",
                "statements",
                "pipe",
                "match",
                "live_arms",
                "parts",
                "fields",
                "arguments",
                "function_arguments",
                "function_type_parameters",
                "captures",
                "scopes",
                "pattern",
                "guards",
                "rotate",
                "suffixes",
                "variants",
            ] {
                let [small, large] = if name == "scopes" {
                    [16, tero_parser::NESTING_LIMIT - 2]
                } else {
                    [1_000, 4_000]
                };
                let before = measure(name, small);
                let after = measure(name, large);
                for (pass, (a, b)) in ["analysis", "validation"]
                    .into_iter()
                    .zip(before.into_iter().zip(after))
                {
                    assert!(
                        a >= small && b > a && b <= 6 * a,
                        "{name} {pass}: {a} -> {b}"
                    );
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn ordinary_closure_entry_work_is_linear() {
    let run = |n| {
        let mut source = String::from(
            "fn apply(next: (Int) => Int, n: Int) -> Int { return next(n); }\n\
             fn count(items: Array<Int>, start: Int) -> Int { return Array.length(items) + start; }\n\
             fn main() -> ExitCode {\n  let items = [1i];\n  let v0 = apply((x) => x, 0i);\n",
        );
        for i in 0..n {
            source.push_str(&format!(
                "  let size{i} = (start) => count(items, start);\n  let v{} = size{i}(v{i});\n",
                i + 1
            ));
        }
        source.push_str(&format!("  return ExitCode.Failure {{ code: v{n} }};\n}}"));
        let input = fixture(&source);
        tero_core::work::take();
        let program = input.lower().unwrap();
        let counts = tero_core::work::take();
        eprintln!(
            "ordinary closures {n}: {} functions, analysis/validation {counts:?}",
            program.functions.len()
        );
        counts
    };
    let small = run(256);
    let large = run(1_024);
    for (before, after) in small.into_iter().zip(large) {
        assert!(
            before >= 256 && after > before && after <= 5 * before,
            "{before} -> {after}"
        );
    }
}
