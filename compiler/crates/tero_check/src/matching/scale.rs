use super::*;

fn integer(n: usize) -> String {
    if n < 1000 {
        format!("{n}i")
    } else {
        format!("{}_{:03}i", n / 1000, n % 1000)
    }
}

fn decimal(n: usize) -> String {
    format!("{}.0d", integer(n).trim_end_matches('i'))
}

fn flat(kind: &str, n: usize) -> VirtualProject {
    let mut arms = String::new();
    let mut decl = String::new();
    let (params, input, args, fallback) = match kind {
        "array" => ("x: Array<Int>", "x", "[1i]", "_"),
        "string" => ("x: String", "x", "\"0\"", "_"),
        "pair" => ("x: Int, y: Int", "x, y", "1i, 1i", "_, _"),
        "decimal" | "decimal_range" => ("x: Decimal", "x", "0.0d", "_"),
        "suffix" | "affix" => ("x: Array<Int>", "x", "[1i]", "_"),
        "payload" => {
            decl = format!(
                "type Tag = {};\n",
                (0..n)
                    .map(|i| format!("| V{i} {{ value: Int }} "))
                    .collect::<String>()
            );
            ("x: Tag", "x", "Tag.V0 { value: 1i }", "")
        }
        "variant" => {
            decl = format!(
                "type Tag = {};\n",
                (0..n).map(|i| format!("| V{i} ")).collect::<String>()
            );
            ("x: Tag", "x", "Tag.V0", "")
        }
        _ => ("x: Int", "x", "0i", "_"),
    };
    for i in 0..n {
        let pat = match kind {
            "or" => (0..n).map(integer).collect::<Vec<_>>().join(" | "),
            "array" => format!("[{}]", (0..n).map(integer).collect::<Vec<_>>().join(", ")),
            "guard" => format!("_ when x == {}", integer(i)),
            "int" => integer(i),
            "range" => format!("{}..={}", integer(2 * i), integer(2 * i + 1)),
            "decimal" => decimal(i),
            "suffix" => format!("[..., {}]", integer(i)),
            "affix" => format!("[{}, ..., {}]", integer(i), integer(i + 1)),
            "decimal_range" => format!("{}..={}", decimal(2 * i), decimal(2 * i + 1)),
            "string" => format!("\"{i}\""),
            "payload" => format!("Tag.V{i} {{ value }}"),
            "variant" => format!("Tag.V{i}"),
            "pair" => format!("{}, {}", integer(i), integer(i)),
            _ => panic!(),
        };
        let rhs = if kind == "payload" {
            "value".to_owned()
        } else {
            integer(i)
        };
        arms.push_str(&format!("{pat} => {rhs},\n"));
        if matches!(kind, "array" | "or") {
            break;
        }
    }
    if !fallback.is_empty() {
        arms.push_str(&format!("{fallback} => -1i,\n"));
    }
    let source = format!(
        "{decl}fn pick({params}) -> Int {{\n  return match {input} {{\n{arms}  }};\n}}\nfn main() -> ExitCode {{\n  return ExitCode.Failure {{ code: pick({args}) }};\n}}\n"
    );
    project("").with_file("app/main.tero", &source)
}

#[test]
fn flat_matches_check_lower_and_drop_on_a_small_stack() {
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            for kind in [
                "int",
                "range",
                "string",
                "variant",
                "payload",
                "pair",
                "or",
                "array",
                "guard",
                "decimal",
                "decimal_range",
                "suffix",
                "affix",
            ] {
                let sizes: &[usize] = match kind {
                    "guard" | "array" => &[16, 256],
                    "or" | "payload" => &[1_000],
                    _ => &[17, 100, 1_000, 10_000],
                };
                for &n in sizes {
                    let p = flat(kind, n);
                    let outcome = compile(&p, BuildMode::Program, Stop::AfterLower);
                    assert!(
                        outcome.diagnostics.is_empty(),
                        "{kind} {n}: {:?}",
                        outcome.diagnostics.first()
                    );
                    assert!(outcome.core.is_some());
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn flat_work_grows_subquadratically() {
    for kind in [
        "int",
        "range",
        "string",
        "variant",
        "pair",
        "decimal",
        "decimal_range",
        "suffix",
        "affix",
    ] {
        let work = |n| {
            let p = flat(kind, n);
            let source = p.files["app/main.tero"].split("fn main").next().unwrap();
            matrix::WORK.set(0);
            inspect(source, |_, plans| {
                if kind == "int" {
                    let mut pending = vec![(&plans[0].tree, 0)];
                    while let Some((node, depth)) = pending.pop() {
                        assert!(depth <= (n + 2).ilog2() + 1);
                        match node {
                            Decision::Test {
                                test: Test::IntRange { .. },
                                then,
                                otherwise,
                                ..
                            } => {
                                pending.push((then, depth + 1));
                                pending.push((otherwise, depth + 1));
                            }
                            Decision::Arm { .. } => {}
                            _ => panic!("expected a binary interval tree"),
                        }
                    }
                }
                if kind == "decimal" {
                    let mut pending = vec![(&plans[0].tree, 0)];
                    while let Some((node, depth)) = pending.pop() {
                        assert!(depth <= (2 * n + 2).ilog2() + 1);
                        match node {
                            Decision::Test {
                                test: Test::DecimalRange { .. },
                                then,
                                otherwise,
                                ..
                            } => {
                                pending.push((then, depth + 1));
                                pending.push((otherwise, depth + 1));
                            }
                            Decision::Arm { .. } => {}
                            _ => panic!("expected a binary interval tree"),
                        }
                    }
                }
            });
            matrix::WORK.get()
        };
        let small = work(512);
        let large = work(1024);
        assert!(
            small >= 512 && large > small && large < 3 * small,
            "{kind}: {small} -> {large}"
        );
    }
}

#[test]
fn interval_dispatch_preserves_first_match_and_guard_failure() {
    let ranges = [
        (9, 12),
        (0, 3),
        (2, 6),
        (6, 10),
        (12, 15),
        (16, 18),
        (20, 22),
        (23, 30),
        (29, 31),
    ];
    let mut arms = String::from("0i..=31i when x == 5i => -1i, ");
    for (i, (lo, hi)) in ranges.iter().enumerate() {
        arms.push_str(&format!("{lo}i..={hi}i => {i}i, "));
    }
    arms.push_str("_ => 99i");
    inspect(&case("Int", &arms), |_, plans| {
        for x in (-1..=32).chain([i64::MIN, i64::MAX]) {
            let mut cursor = &plans[0].tree;
            let arm = loop {
                match cursor {
                    Decision::Test {
                        test: Test::IntRange { low, high },
                        then,
                        otherwise,
                        ..
                    } => {
                        cursor = if (*low..=*high).contains(&x) {
                            then
                        } else {
                            otherwise
                        };
                    }
                    Decision::Arm {
                        guarded: true,
                        arm: 0,
                        otherwise: Some(next),
                        ..
                    } if x != 5 => {
                        cursor = next;
                    }
                    Decision::Arm { arm, .. } => break *arm as usize,
                    _ => panic!("unexpected interval plan"),
                }
            };
            let expected = if x == 5 {
                0
            } else {
                1 + ranges
                    .iter()
                    .position(|&(lo, hi)| (lo..=hi).contains(&x))
                    .unwrap_or(ranges.len())
            };
            assert_eq!(arm, expected, "x={x}");
        }
    });
}

#[test]
fn long_failures_report_the_uncovered_value_and_redundant_arm() {
    let literals = (0..1_000).map(integer).collect::<Vec<_>>().join(" | ");
    rejects(
        &case("Int", &format!("{literals} => 0i, 999i => 1i, _ => 2i")),
        arm::UNREACHABLE,
    );
    let items = vec!["0i"; 1_000].join(", ");
    let mut last = vec!["0i"; 999];
    last.push("1i");
    let source = case(
        "Array<Int>",
        &format!("[{items}] => 1i, [{}] => 2i", last.join(", ")),
    );
    rejects(&source, coverage::COMPLETE);
}
