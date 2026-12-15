mod support;

use support::*;

const WATCHED: [&str; 3] = ["rt_decimal", "rt_storage_allocate", "rt_array_slice"];

fn literal(count: usize) -> String {
    format!("{}_{:03}i", count / 1000, count % 1000)
}

fn program_of(from_end: bool, count: usize) -> String {
    let (pattern, next) = if from_end {
        ("[...init, last]", "init, sum + last")
    } else {
        ("[first, ...rest]", "rest, sum + first")
    };
    format!(
        r#"from "@tero/host" import {{ Console, native_console }};

fn total(items: Array<Decimal>, sum: Decimal) -> Decimal {{
  return match items {{
    {pattern} => total({next}),
    [] => sum,
  }};
}}

fn main() -> ExitCode {{
  with native_console();
  let items = Array.map(Array.range(0i, {}), (index) => Int.to_decimal(index));
  let sum = total(items, 0.0d);
  Console.print("{{sum}}");
  return ExitCode.Success;
}}
"#,
        literal(count)
    )
}

fn counts_of(from_end: bool, count: usize) -> Vec<u64> {
    let mut project = program("hello");
    project.insert("app/main.tero", &program_of(from_end, count));
    let bytes = compile_valid(&project);
    let name = format!("array-rest-{from_end}-{count}");
    let run = run_everywhere(&name, &bytes);
    assert_eq!(run.stdout, format!("{}.0\n", count * (count - 1) / 2));
    assert_eq!(run.end, exit_line(0));
    count_calls(&name, &bytes, &WATCHED)
}

#[test]
fn a_tail_loop_that_peels_the_last_item_does_the_work_of_one_that_peels_the_first() {
    for count in [1_000, 2_000] {
        let from_end = counts_of(true, count);
        let from_front = counts_of(false, count);
        assert_eq!(
            from_end, from_front,
            "[matching.array.rest_position] {count}"
        );
        assert!(
            from_end[0] >= count as u64,
            "an addition for each item: {from_end:?}"
        );
    }
}

#[test]
fn doubling_the_array_doubles_the_runtime_calls_of_a_tail_loop_over_the_last_item() {
    let small = counts_of(true, 1_000);
    let large = counts_of(true, 2_000);
    for (index, name) in WATCHED.iter().enumerate() {
        assert!(
            large[index] >= small[index] && large[index] <= small[index] * 2 + 8,
            "[matching.array.rest_position] {name}: {} at 1000, {} at 2000",
            small[index],
            large[index]
        );
    }
    assert!(large[0] > small[0] + 900, "{small:?} {large:?}");
}
