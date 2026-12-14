mod support;

use support::*;

fn project_of(source: &str) -> tero_base::VirtualProject {
    let mut project = program("hello");
    project.insert("app/main.tero", source);
    project
}

const SCALARS: &str = r#"from "@tero/host" import { Console, native_console };

let limit = 5i;
let ratio = 2.5f;
let price = 12.50d;
let greeting = "hi";
let loud = true;
let opening = @2026-12-14;
let span = Duration.hours(2i);
let madrid = TimeZone.from("Europe/Madrid");
let december = Date.to_year_month(@2026-12-14);

fn main() -> ExitCode {
  with native_console();
  Console.print("{limit} {ratio} {price} {greeting} {loud}");
  Console.print("{opening} {span} {madrid} {december}");
  return ExitCode.Success;
}
"#;

#[test]
fn constants_of_numbers_text_and_every_buildable_time_type_are_read_where_they_are_used() {
    let run = run_everywhere("constants", &compile_valid(&project_of(SCALARS)));
    assert_eq!(
        run.stdout,
        "5 2.5 12.50 hi true\n2026-12-14 PT2H Europe/Madrid 2026-12\n"
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

const REFERRING: &str = r#"from "@tero/host" import { Console, native_console };

type Config = { name: String, limit: Int, tags: Array<String>, opens: Time };

let base = 5i;
let doubled = base;
let tags = ["red", "blue"];
let config = Config { name: "main", limit: doubled, tags, opens: @09:30 };
let table = #{ "one": 1i, "two": doubled };

fn describe(index: Int) -> String {
  let limit = config.limit;
  let name = config.name;
  return "{name} {limit} {index}";
}

fn lookup(key: String) -> Int {
  return match Map.get(table, key) {
    Option.Some { value } => value,
    Option.None => 0i,
  };
}

effect Settings {
  limit() -> Int;
}

handler fixed() -> Settings {
  let kept = config;

  limit() {
    return kept.limit + base;
  }
}

needs Settings
fn read_limit() -> Int {
  return Settings.limit();
}

fn main() -> ExitCode {
  with native_console();
  Console.print(describe(3i));
  let show = (suffix) => "{suffix} {doubled} {config.name}";
  Console.print(show("closure"));
  let two = lookup("two");
  let missing = lookup("three");
  Console.print("{two} {missing}");
  with fixed();
  let seen = read_limit();
  Console.print("{seen}");
  let opens = config.opens;
  Console.print("{opens}");
  return ExitCode.Success;
}
"#;

#[test]
fn constants_refer_to_constants_and_are_read_from_functions_closures_and_handlers() {
    let run = run_everywhere("constants-refer", &compile_valid(&project_of(REFERRING)));
    assert_eq!(run.stdout, "main 5 3\nclosure 5 main\n5 0\n10\n09:30:00\n");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

fn big_maps() -> String {
    let rows = |key: &dyn Fn(usize) -> String| -> String {
        (0..40)
            .map(|index| format!("{}: {index}i", key(index)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let items = (0..30)
        .map(|index| format!("{index}i"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        r#"from "@tero/host" import {{ Console, native_console }};

type Point = {{ x: Int, y: Int }};

let by_number = #{{ {numbers} }};
let by_text = #{{ {texts} }};
let by_point = #{{ {points} }};
let by_day = #{{ {days} }};
let members = #[{items}];

fn number(key: Int) -> Int {{
  return match Map.get(by_number, key) {{
    Option.Some {{ value }} => value,
    Option.None => -1i,
  }};
}}

fn text(key: String) -> Int {{
  return match Map.get(by_text, key) {{
    Option.Some {{ value }} => value,
    Option.None => -1i,
  }};
}}

fn point(key: Point) -> Int {{
  return match Map.get(by_point, key) {{
    Option.Some {{ value }} => value,
    Option.None => -1i,
  }};
}}

fn day(key: Date) -> Int {{
  return match Map.get(by_day, key) {{
    Option.Some {{ value }} => value,
    Option.None => -1i,
  }};
}}

fn main() -> ExitCode {{
  with native_console();
  let first = number(0i);
  let last = number(39i);
  let none = number(40i);
  Console.print("{{first}} {{last}} {{none}}");
  let apple = text("key 7");
  let other = text("key 40");
  Console.print("{{apple}} {{other}}");
  let corner = point(Point {{ x: 3i, y: 6i }});
  let off = point(Point {{ x: 3i, y: 7i }});
  Console.print("{{corner}} {{off}}");
  let monday = day(@2026-01-14);
  let later = day(@2026-03-01);
  Console.print("{{monday}} {{later}}");
  let grown = Map.insert(by_number, 100i, 100i);
  let replaced = Map.insert(by_number, 5i, 500i);
  let size = Map.size(grown);
  let kept = Map.size(by_number);
  Console.print("{{size}} {{kept}}");
  let has = Set.contains(members, 29i);
  let lacks = Set.contains(members, 30i);
  Console.print("{{has}} {{lacks}}");
  let again = number(5i);
  Console.print("{{again}}");
  let fresh = match Map.get(replaced, 5i) {{
    Option.Some {{ value }} => value,
    Option.None => -1i,
  }};
  Console.print("{{fresh}}");
  return ExitCode.Success;
}}
"#,
        numbers = rows(&|index| format!("{index}i")),
        texts = rows(&|index| format!("\"key {index}\"")),
        points = rows(&|index| format!(
            "Point {{ x: {}i, y: {}i }}",
            index / 2,
            index * 2 / 2 + index % 2
        )),
        days = rows(&|index| format!("@2026-{:02}-{:02} ", 1 + index / 28, 1 + index % 28)),
    )
}

#[test]
fn map_and_set_constants_with_an_index_find_every_key_whatever_the_key_type() {
    let run = run_everywhere(
        "constants-big-maps",
        &compile_valid(&project_of(&big_maps())),
    );
    assert_eq!(
        run.stdout,
        "0 39 -1\n7 -1\n6 -1\n13 -1\n41 40\ntrue false\n5\n500\n"
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}
