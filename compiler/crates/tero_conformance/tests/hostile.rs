mod support;

use support::*;
use tero_ast::NodeIdGen;
use tero_base::{BuildMode, Code, Diagnostics, FileKind, Origin, SourceMap};
use tero_driver::{Phase, Stop, compile};

struct FrontEnd {
    tokens: usize,
    lexer_diagnostics: usize,
    parser_diagnostics: usize,
}

fn front_end(text: &str, kind: FileKind) -> FrontEnd {
    let mut map = SourceMap::default();
    let id = map.add("app/values.tero", text, kind, Origin::User);
    let mut diagnostics = Diagnostics::new();
    let tokens = tero_lexer::lex(map.get(id), &mut diagnostics);
    let lexer_diagnostics = diagnostics.len();
    let mut ids = NodeIdGen::default();
    tero_parser::parse(map.get(id), &tokens, &mut ids, &mut diagnostics);
    FrontEnd {
        tokens: tokens.len(),
        lexer_diagnostics,
        parser_diagnostics: diagnostics.len() - lexer_diagnostics,
    }
}

const FIVE_MEGABYTES: usize = 5 * 1024 * 1024;

fn repeated(unit: &str, bytes: usize) -> String {
    unit.repeat(bytes / unit.len())
}

const SEEDS: &[&str] = &[
    "let total = 1_000i + 2i;\n",
    "let name = \"a {b.c} \\n \\{ \";\n",
    "// a comment\nlet d = @2026-12-14T09:00:30.5+01:00;\n",
    "let text = `\n  one {b}\n  two\n`;\n",
    "fn f<T>(a: Array<T>, g: (Int) => Int) -> Option<T> {\n  return match a {\n    [first, ...rest] when first == 1i => Option.None,\n    _ => Option.None,\n  };\n}\n",
    "type Page<T, E> = { item: T, error: E };\ntype Stage =\n  | NotDue\n  | Final { days: Int };\n",
    "let x = a |> f(%) |> g(1i, %);\nlet y = try f(1.5f) else (e) => 0i;\n",
    "effect Log {\n  write(text: String) -> Unit;\n}\nhandler h() -> Log {\n  write(text) {\n    let _ = text;\n  }\n}\n",
    "machine M<C> {\n  state S { on e => stay; }\n}\n",
];

const HOSTILE_CHARACTERS: &[char] = &[
    '\0',
    '\u{1}',
    '\u{7}',
    '\u{8}',
    '\t',
    '\r',
    '\u{b}',
    '\u{c}',
    '\u{1b}',
    ' ',
    '!',
    '"',
    '#',
    '$',
    '%',
    '&',
    '\'',
    '(',
    ')',
    '*',
    '+',
    ',',
    '-',
    '.',
    '/',
    '0',
    ':',
    ';',
    '<',
    '=',
    '>',
    '?',
    '@',
    'A',
    '[',
    '\\',
    ']',
    '^',
    '_',
    '`',
    'a',
    '{',
    '|',
    '}',
    '~',
    '\u{7f}',
    '\u{80}',
    '\u{a0}',
    '\u{ad}',
    '\u{e9}',
    '\u{3b1}',
    '\u{7ff}',
    '\u{800}',
    '\u{200b}',
    '\u{2028}',
    '\u{2029}',
    '\u{feff}',
    '\u{fffd}',
    '\u{ffff}',
    '\u{10000}',
    '\u{1f600}',
    '\u{10ffff}',
];

#[test]
fn every_byte_value_alone_is_read_without_panic() {
    for value in 0u32..=0xff {
        let character = char::from_u32(value).unwrap();
        for kind in [
            FileKind::Source,
            FileKind::Project,
            FileKind::Module,
            FileKind::Test,
        ] {
            front_end(&character.to_string(), kind);
        }
    }
}

#[test]
fn a_hostile_character_at_every_position_of_a_valid_file_is_read_without_panic() {
    for seed in SEEDS {
        let boundaries: Vec<usize> = seed
            .char_indices()
            .map(|(index, _)| index)
            .chain([seed.len()])
            .collect();
        for position in boundaries {
            for character in HOSTILE_CHARACTERS {
                let mut text = String::from(*seed);
                text.insert(position, *character);
                front_end(&text, FileKind::Source);
            }
        }
    }
}

#[test]
fn a_valid_file_cut_at_every_character_is_read_without_panic() {
    for seed in SEEDS {
        for (position, _) in seed.char_indices().chain([(seed.len(), ' ')]) {
            for kind in [FileKind::Source, FileKind::Test, FileKind::Module] {
                front_end(&seed[..position], kind);
            }
        }
    }
    for name in common_program_files() {
        let text = std::fs::read_to_string(&name).unwrap();
        for (position, _) in text.char_indices() {
            front_end(&text[..position], FileKind::Source);
        }
    }
}

fn common_program_files() -> Vec<std::path::PathBuf> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../programs");
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "tero")
            {
                found.push(path);
            }
        }
    }
    found
}

#[test]
fn a_file_that_is_one_unterminated_string_gives_one_diagnostic() {
    let text = format!("let a = \"{}", "a".repeat(FIVE_MEGABYTES));
    let read = front_end(&text, FileKind::Source);
    assert_eq!(read.lexer_diagnostics, 1);
}

#[test]
fn a_file_that_is_one_unterminated_backtick_string_gives_one_diagnostic() {
    let text = format!("let a = `{}", repeated("aaaaaaa\n", FIVE_MEGABYTES));
    let read = front_end(&text, FileKind::Source);
    assert_eq!(read.lexer_diagnostics, 1);
}

#[test]
fn a_file_that_is_one_unterminated_block_comment_gives_one_diagnostic() {
    let text = format!("/*{}", "a".repeat(FIVE_MEGABYTES));
    let read = front_end(&text, FileKind::Source);
    assert_eq!(read.lexer_diagnostics, 1);
}

#[test]
fn a_file_that_is_one_line_comment_gives_none() {
    let text = format!("//{}", "a".repeat(FIVE_MEGABYTES));
    let read = front_end(&text, FileKind::Source);
    assert_eq!(read.lexer_diagnostics + read.parser_diagnostics, 0);
}

#[test]
fn a_five_megabyte_name_and_a_five_megabyte_number_are_one_token_each() {
    let name = front_end(&"a".repeat(FIVE_MEGABYTES), FileKind::Source);
    assert_eq!(name.tokens, 2);
    let number = front_end(
        &format!("{}i", "9".repeat(FIVE_MEGABYTES)),
        FileKind::Source,
    );
    assert_eq!(number.tokens, 1);
    assert_eq!(number.lexer_diagnostics, 1);
}

#[test]
fn five_megabytes_of_unclosed_brackets_give_one_parser_diagnostic() {
    for unit in ["(", "[", "{", "a<", "not ", "#{", "#[", "- "] {
        let read = front_end(&repeated(unit, FIVE_MEGABYTES), FileKind::Source);
        assert!(
            read.parser_diagnostics <= 1,
            "{unit:?}: {}",
            read.parser_diagnostics
        );
    }
}

#[test]
fn five_megabytes_of_open_braces_in_one_string_give_one_diagnostic() {
    let text = format!("let a = \"{}\";\n", "{".repeat(FIVE_MEGABYTES));
    assert_eq!(front_end(&text, FileKind::Source).lexer_diagnostics, 1);
    let text = format!("let a = `\n{}\n`;\n", "{".repeat(FIVE_MEGABYTES));
    assert_eq!(front_end(&text, FileKind::Source).lexer_diagnostics, 1);
}

#[test]
fn five_megabytes_of_statements_and_declarations_are_read() {
    let statements = front_end(&repeated("let x = 1i;\n", FIVE_MEGABYTES), FileKind::Source);
    assert_eq!(
        statements.lexer_diagnostics + statements.parser_diagnostics,
        0
    );
    let functions = front_end(
        &repeated("fn f() -> Int {\n  return 1i;\n}\n", FIVE_MEGABYTES),
        FileKind::Source,
    );
    assert_eq!(
        functions.lexer_diagnostics + functions.parser_diagnostics,
        0
    );
}

#[test]
fn five_megabytes_of_every_ascii_byte_are_read_without_panic() {
    let mut text = String::new();
    while text.len() < FIVE_MEGABYTES {
        text.extend((0u8..=0x7f).map(char::from));
    }
    front_end(&text, FileKind::Source);
}

#[test]
fn five_megabytes_of_every_two_byte_character_are_read_without_panic() {
    let mut text = String::new();
    while text.len() < FIVE_MEGABYTES {
        text.extend((0x80u32..=0x7ff).filter_map(char::from_u32));
    }
    front_end(&text, FileKind::Source);
}

#[test]
fn many_files_in_one_module_are_resolved_in_one_pass() {
    let files: Vec<(String, String)> = (0..4_000)
        .map(|index| {
            (
                format!("app/part_{index}.tero"),
                format!("type Part{index} = {{}};\n"),
            )
        })
        .collect();
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let compilation = compile(&hello_with(&refs), BuildMode::Program, Stop::AfterCheck);
    assert_eq!(
        compilation.completed,
        Phase::Checked,
        "{:?}",
        rendered(&compilation)
    );
}

#[test]
fn many_names_in_one_function_and_one_type_are_resolved_in_one_pass() {
    let lets: String = (0..100_000)
        .map(|index| format!("  let name_{index} = 1i;\n"))
        .collect();
    let function = format!("fn many() -> Int {{\n{lets}  return 1i;\n}}\n");
    let compilation = compile_files(&[("app/values.tero", &function)]);
    assert_eq!(compilation.diagnostics.len(), 100_000);
    assert!(
        compilation
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code == Code::Rule(tero_rules::names::unused::BINDING))
    );
    let fields: String = (0..100_000)
        .map(|index| format!("  field_{index}: Int,\n"))
        .collect();
    let variants: String = (0..100_000)
        .map(|index| format!("  | Variant{index}\n"))
        .collect();
    let types = format!("type Wide = {{\n{fields}}};\ntype Long =\n{variants};\n");
    let compilation = compile(
        &hello_with(&[("app/types.tero", &types)]),
        BuildMode::Program,
        Stop::AfterCheck,
    );
    assert_eq!(
        compilation.completed,
        Phase::Checked,
        "{:?}",
        rendered(&compilation).len()
    );
}
