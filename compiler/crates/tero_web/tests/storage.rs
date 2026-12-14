mod support;

use support::*;
use tero_base::VirtualProject;

fn with_main(main: &str) -> VirtualProject {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    project
}

fn printed(name: &str, body: &str) -> String {
    let main = format!(
        "from \"@tero/host\" import {{ Console, native_console }};\n\nfn main() -> ExitCode {{\n  with native_console();\n{body}\n  return ExitCode.Success;\n}}\n"
    );
    let bytes = compile_valid(&with_main(&main));
    let run = run_everywhere(name, &bytes);
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
    run.stdout
}

#[test]
fn arrays_grow_by_append_prepend_and_concat_without_changing_the_values_they_grew_from() {
    let out = printed(
        "arrays",
        r#"  let words = ["b", "a", "c"];
  let appended = [...words, "d"];
  let prepended = ["z", ...words];
  let joined = Array.concat(words, appended);
  let other = [...words, "e"];
  let size = Array.length(joined);
  Console.print(String.join(words, ","));
  Console.print(String.join(appended, ","));
  Console.print(String.join(prepended, ","));
  Console.print(String.join(joined, ","));
  Console.print(String.join(other, ","));
  Console.print("{size}");"#,
    );
    assert_eq!(out, "b,a,c\nb,a,c,d\nz,b,a,c\nb,a,c,b,a,c,d\nb,a,c,e\n7\n");
}

#[test]
fn an_array_literal_with_one_spread_copies_the_spread_between_its_items() {
    let out = printed(
        "spread-literal",
        r#"  let words = ["b", "c"];
  let around = ["a", ...words, "d", "e"];
  let size = Array.length(around);
  Console.print(String.join(around, ""));
  Console.print("{size}");"#,
    );
    assert_eq!(out, "abcde\n5\n");
}

#[test]
fn array_functions_without_a_body_run_in_the_runtime() {
    let out = printed(
        "array-functions",
        r#"  let words = ["a", "b", "c", "d"];
  let reversed = Array.reverse(words);
  let middle = Array.slice(words, 1i, 3i);
  let clamped = Array.slice(words, -5i, 99i);
  let repeated = Array.repeat("ab", 3i);
  let none = Array.repeat("ab", 0i);
  let range = Array.range(3i, 8i);
  let empty = Array.empty<String>();
  let count = Array.length(range);
  let kept = Array.length(none);
  Console.print(String.join(reversed, ""));
  Console.print(String.join(middle, ""));
  Console.print(String.join(clamped, ""));
  Console.print(String.join(repeated, "-"));
  Console.print(String.join(empty, "-"));
  Console.print("{count} {kept}");"#,
    );
    assert_eq!(out, "dcba\nbc\nabcd\nab-ab-ab\n\n5 0\n");
}

#[test]
fn strings_are_read_and_cut_by_code_point() {
    let out = printed(
        "strings",
        r#"  let text = "  año nuevo,  Ñandú  ";
  let trimmed = String.trim(text);
  let length = String.length(trimmed);
  let upper = String.to_upper(trimmed);
  let lower = String.to_lower(upper);
  let sliced = String.slice(trimmed, 1i, 6i);
  let points = String.join(String.code_points("año"), "|");
  let parts = String.join(String.split("a,,b", ","), ";");
  let replaced = String.replace("aaaa", "aa", "b");
  let repeated = String.repeat("ab", 3i);
  let start = String.trim_start("  x ");
  let end = String.trim_end(" x  ");
  Console.print("{length}");
  Console.print(upper);
  Console.print(lower);
  Console.print(sliced);
  Console.print(points);
  Console.print(parts);
  Console.print(replaced);
  Console.print(repeated);
  Console.print("[{start}][{end}]");"#,
    );
    assert_eq!(
        out,
        "17\nAÑO NUEVO,  ÑANDÚ\naño nuevo,  ñandú\nño nu\na|ñ|o\na;;b\nbb\nababab\n[x ][ x]\n"
    );
}

#[test]
fn sets_keep_insertion_order_and_drop_repeats() {
    let out = printed(
        "sets",
        r#"  let names = #["ada", "grace", "alan"];
  let more = Set.insert(Set.insert(names, "grace"), "edsger");
  let again = Set.insert(more, "ada");
  let fewer = Set.remove(again, "grace");
  let size = Set.size(names);
  let more_size = Set.size(again);
  Console.print(String.join(Set.to_array(names), ","));
  Console.print(String.join(Set.to_array(again), ","));
  Console.print(String.join(Set.to_array(fewer), ","));
  Console.print("{size} {more_size}");"#,
    );
    assert_eq!(
        out,
        "ada,grace,alan\nada,grace,alan,edsger\nada,alan,edsger\n3 4\n"
    );
}

#[test]
fn maps_count_their_entries_and_forget_removed_keys() {
    let out = printed(
        "maps",
        r#"  let ages = #{ "ada": 36i, "grace": 45i, "alan": 41i };
  let more = Map.insert(ages, "edsger", 72i);
  let replaced = Map.insert(more, "ada", 37i);
  let fewer = Map.remove(replaced, "grace");
  let absent = Map.remove(fewer, "nobody");
  let before = Map.size(ages);
  let after = Map.size(replaced);
  let removed = Map.size(fewer);
  let same = Map.size(absent);
  Console.print("{before} {after} {removed} {same}");"#,
    );
    assert_eq!(out, "3 4 3 3\n");
}

fn ended(name: &str, body: &str) -> (String, String) {
    let main = format!(
        "from \"@tero/host\" import {{ Console, native_console }};\n\nfn main() -> ExitCode {{\n  with native_console();\n{body}\n  return ExitCode.Success;\n}}\n"
    );
    let bytes = compile_valid(&with_main(&main));
    let run = run_everywhere(name, &bytes);
    (run.stdout, run.end)
}

fn memory_defect(line: u32, column: u32) -> String {
    format!(
        r#"{{"event":"defect","end":{{"kind":"defect","defect":{{"rule":"memory.defect.memory","site":{{"path":"app/main.tero","line":{line},"column":{column}}}}}}}}}"#
    )
}

#[test]
fn a_range_that_cannot_fit_in_memory_is_the_memory_defect_at_the_call() {
    let (stdout, end) = ended(
        "range-defect",
        r#"  Console.print("before");
  let big = Array.range(0i, 5_000_000_000i);
  let count = Array.length(big);
  Console.print("{count}");"#,
    );
    assert_eq!(stdout, "before\n");
    assert_eq!(end, memory_defect(6, 13));
}

#[test]
fn a_repeat_count_beyond_the_largest_array_is_the_memory_defect_at_the_call() {
    let (stdout, end) = ended(
        "repeat-defect",
        r#"  let big = Array.repeat("x", 3_000_000_000i);
  let count = Array.length(big);
  Console.print("{count}");"#,
    );
    assert_eq!(stdout, "");
    assert_eq!(end, memory_defect(5, 13));
}

#[test]
fn a_text_longer_than_the_largest_string_is_the_memory_defect_at_the_call() {
    let (stdout, end) = ended(
        "text-defect",
        r#"  let big = String.repeat("abcdefgh", 400_000_000i);
  Console.print(big);"#,
    );
    assert_eq!(stdout, "");
    assert_eq!(end, memory_defect(5, 13));
}
