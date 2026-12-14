use tero_base::{PathSegment, StringLiteral, StringPart};
use tero_rules::lexical;

use super::{covered, kinds, lex_text, rejected_with, single_kind, undecided_with};
use crate::TokenKind;

fn text_part(text: &str) -> StringPart {
    StringPart::Text(text.to_string())
}

fn interpolation(segments: &[(&str, u32, u32)], start: u32, end: u32) -> StringPart {
    StringPart::Interpolation {
        path: segments
            .iter()
            .map(|segment| path_segment(*segment))
            .collect(),
        start,
        end,
    }
}

fn path_segment((text, start, end): (&str, u32, u32)) -> PathSegment {
    PathSegment {
        text: text.to_string(),
        start,
        end,
    }
}

fn single_line(parts: Vec<StringPart>) -> TokenKind {
    TokenKind::String(StringLiteral {
        parts,
        multi_line: false,
    })
}

#[test]
fn plain_strings_are_accepted() {
    assert_eq!(
        single_kind("\"hello\""),
        single_line(vec![text_part("hello")])
    );
    assert_eq!(single_kind("\"\""), single_line(vec![]));
    assert_eq!(
        single_kind("\"caf\u{e9} \u{1f600}\""),
        single_line(vec![text_part("caf\u{e9} \u{1f600}")])
    );
}

#[test]
fn all_escapes_are_applied() {
    assert_eq!(
        single_kind(r#""a\nb\tc\"d\\e\{f""#),
        single_line(vec![text_part("a\nb\tc\"d\\e{f")])
    );
}

#[test]
fn a_comment_marker_inside_a_string_is_text() {
    assert_eq!(
        single_kind("\"see // here\""),
        single_line(vec![text_part("see // here")])
    );
}

#[test]
fn a_tab_inside_a_string_is_text() {
    assert_eq!(
        single_kind("\"a\tb\""),
        single_line(vec![text_part("a\tb")])
    );
}

#[test]
fn any_other_escape_breaks_escape_closed() {
    for text in [
        r#""C:\temp\docs""#,
        r#""\u0041""#,
        r#""\r""#,
        r#""\x""#,
        r#""\0""#,
    ] {
        rejected_with(text, lexical::string::ESCAPE_CLOSED);
    }
}

#[test]
fn the_escape_diagnostic_covers_the_backslash_and_its_character() {
    let text = r#""a\qb""#;
    let diagnostic = rejected_with(text, lexical::string::ESCAPE_CLOSED);
    assert_eq!(covered(text, &diagnostic), "\\q");
}

#[test]
fn a_line_break_in_a_double_quoted_string_breaks_one_line() {
    let text = "\"Dear customer,\nyour invoice is late.\"";
    rejected_with(text, lexical::string::ONE_LINE);
}

#[test]
fn a_string_cut_by_a_line_break_gives_one_diagnostic_and_resumes_after_it() {
    let text = "let greeting = \"Dear customer,\nyour invoice is late.\";\nlet x = 1i;";
    let diagnostic = rejected_with(text, lexical::string::ONE_LINE);
    assert!(covered(text, &diagnostic).starts_with("\"Dear customer,"));
}

#[test]
fn a_string_without_closing_quote_at_the_end_of_the_file_breaks_quotes() {
    rejected_with("\"abc", lexical::string::QUOTES);
}

#[test]
fn an_interpolation_holds_a_name_or_a_field_path() {
    assert_eq!(
        single_kind("\"{days}\""),
        single_line(vec![interpolation(&[("days", 2, 6)], 1, 7)])
    );
    assert_eq!(
        single_kind("\"{invoice.id} is {days} days late\""),
        single_line(vec![
            interpolation(&[("invoice", 2, 9), ("id", 10, 12)], 1, 13),
            text_part(" is "),
            interpolation(&[("days", 18, 22)], 17, 23),
            text_part(" days late"),
        ])
    );
}

#[test]
fn interpolation_offsets_are_file_offsets() {
    let text = "let n = \"a{x.y}b\";";
    let (tokens, diagnostics) = lex_text(text);
    assert!(diagnostics.is_empty());
    let TokenKind::String(literal) = &tokens[3].kind else {
        panic!("expected a string");
    };
    let StringPart::Interpolation { start, end, .. } = &literal.parts[1] else {
        panic!("expected an interpolation");
    };
    assert_eq!(&text[*start as usize..*end as usize], "{x.y}");
    let StringPart::Interpolation { path, .. } = &literal.parts[1] else {
        unreachable!();
    };
    assert_eq!(&text[path[0].start as usize..path[0].end as usize], "x");
    assert_eq!(&text[path[1].start as usize..path[1].end as usize], "y");
}

#[test]
fn an_interpolation_that_is_not_a_path_breaks_interpolation_form() {
    for text in [
        "\"{Invoice.days_overdue(invoice, today)} days late\"",
        "\"{}\"",
        "\"{a + b}\"",
        "\"{Invoice}\"",
        "\"{a.}\"",
        "\"{a..b}\"",
        "\"{1}\"",
    ] {
        rejected_with(text, lexical::interpolation::FORM);
    }
}

#[test]
fn whitespace_inside_interpolation_braces_is_undecided() {
    for text in ["\"{ days }\"", "\"{days }\"", "\"{ days}\""] {
        undecided_with(text, lexical::interpolation::SPACING);
    }
}

#[test]
fn an_open_brace_without_a_close_breaks_string_brace() {
    for text in ["\"a { b\"", "\"{\"", "\"hello {\""] {
        let diagnostic = rejected_with(text, lexical::string::BRACE);
        assert_eq!(covered(text, &diagnostic), "{");
    }
}

#[test]
fn an_escaped_open_brace_is_text() {
    assert_eq!(
        single_kind(r#""a\{b""#),
        single_line(vec![text_part("a{b")])
    );
}

#[test]
fn a_close_brace_that_closes_nothing_is_undecided() {
    undecided_with("\"a } b\"", lexical::string::CLOSE_BRACE);
}

#[test]
fn strings_do_not_swallow_the_code_after_them() {
    assert_eq!(kinds("\"a\" \"b\"").len(), 2);
}

fn multi_line(parts: Vec<StringPart>) -> TokenKind {
    TokenKind::String(StringLiteral {
        parts,
        multi_line: true,
    })
}

#[test]
fn a_backtick_string_removes_its_common_indentation_and_edges() {
    let text = "let body = `\n  Hello,\n    world.\n  `;";
    let (tokens, diagnostics) = lex_text(text);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        tokens[3].kind,
        multi_line(vec![text_part("Hello,\n  world.")])
    );
}

#[test]
fn the_closing_backtick_may_sit_at_the_start_of_its_line() {
    let (tokens, diagnostics) = lex_text("`\n  a\n  b\n`");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(tokens[0].kind, multi_line(vec![text_part("a\nb")]));
}

#[test]
fn the_closing_backtick_may_follow_text_on_its_line() {
    let (tokens, diagnostics) = lex_text("`\n  a\n  b`");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(tokens[0].kind, multi_line(vec![text_part("a\nb")]));
}

#[test]
fn an_empty_backtick_string_is_accepted() {
    let (tokens, diagnostics) = lex_text("`\n`");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(tokens[0].kind, multi_line(vec![]));
}

#[test]
fn a_backtick_string_holds_interpolations() {
    let text = "`\n  Hello {customer.name},\n  {days} days.\n  `";
    let (tokens, diagnostics) = lex_text(text);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let TokenKind::String(literal) = &tokens[0].kind else {
        panic!("expected a string");
    };
    assert!(literal.multi_line);
    assert_eq!(literal.parts.len(), 5);
    assert_eq!(literal.parts[0], text_part("Hello "));
    let StringPart::Interpolation { path, start, end } = &literal.parts[1] else {
        panic!("expected an interpolation");
    };
    assert_eq!(&text[*start as usize..*end as usize], "{customer.name}");
    let segment_texts: Vec<&str> = path
        .iter()
        .map(|segment| &text[segment.start as usize..segment.end as usize])
        .collect();
    assert_eq!(segment_texts, ["customer", "name"]);
    assert_eq!(
        path.iter()
            .map(|segment| segment.text.as_str())
            .collect::<Vec<_>>(),
        ["customer", "name"]
    );
    assert_eq!(literal.parts[2], text_part(",\n"));
    assert_eq!(literal.parts[4], text_part(" days."));
}

#[test]
fn a_line_that_starts_with_an_interpolation_has_no_indentation() {
    let (tokens, diagnostics) = lex_text("`\n{a}\n  b\n`");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let TokenKind::String(literal) = &tokens[0].kind else {
        panic!("expected a string");
    };
    assert_eq!(literal.parts.len(), 2);
    assert_eq!(literal.parts[1], text_part("\n  b"));
}

#[test]
fn a_backtick_string_on_one_line_breaks_multi_line_span() {
    rejected_with("`overdue`", lexical::multi_line::SPAN);
}

#[test]
fn text_on_the_opening_line_breaks_multi_line_edges() {
    rejected_with("`text\nmore\n`", lexical::multi_line::EDGES);
}

#[test]
fn a_backtick_string_without_closing_backtick_breaks_multi_line_backtick() {
    rejected_with("`\n  text\n", lexical::multi_line::BACKTICK);
}

#[test]
fn a_backslash_in_a_backtick_string_is_undecided() {
    undecided_with("`\n  a\\nb\n`", lexical::multi_line::ESCAPES);
}

#[test]
fn mixed_indentation_in_a_backtick_string_is_undecided() {
    undecided_with("`\n \ta\n  b\n`", lexical::multi_line::MIXED_INDENT);
    undecided_with("`\n\ta\n  b\n`", lexical::multi_line::MIXED_INDENT);
}

#[test]
fn consistent_tab_indentation_in_a_backtick_string_is_accepted() {
    let (tokens, diagnostics) = lex_text("`\n\ta\n\t\tb\n`");
    assert!(
        diagnostics.iter().all(|diagnostic| matches!(
            diagnostic.code,
            tero_base::Code::Undecided(rule) if rule == lexical::space::TAB
        )),
        "{diagnostics:?}"
    );
    assert_eq!(diagnostics.len(), 0);
    assert_eq!(tokens[0].kind, multi_line(vec![text_part("a\n\tb")]));
}

#[test]
fn a_blank_line_that_changes_the_common_indentation_is_undecided() {
    undecided_with("`\n  a\n\n  b\n`", lexical::multi_line::BLANK_LINES);
    undecided_with("`\n    a\n  \n    b\n`", lexical::multi_line::BLANK_LINES);
}

#[test]
fn a_blank_line_that_does_not_change_the_common_indentation_is_accepted() {
    let (tokens, diagnostics) = lex_text("`\n  a\n  \n  b\n`");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(tokens[0].kind, multi_line(vec![text_part("a\n\nb")]));
}

#[test]
fn a_backtick_string_keeps_a_quote_and_a_comment_marker() {
    let (tokens, diagnostics) = lex_text("`\n  say \"hi\" // not a comment\n`");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        tokens[0].kind,
        multi_line(vec![text_part("say \"hi\" // not a comment")])
    );
}

#[test]
fn a_multi_line_string_ends_on_a_later_line() {
    let (tokens, _) = lex_text("let a = `\n  x\n`;");
    assert_eq!(tokens[3].line, 0);
    assert_eq!(tokens[3].end_line, 2);
}

fn brace_search_steps(text: &str) -> usize {
    crate::string::BRACE_SEARCH_STEPS.with(|steps| steps.set(0));
    let (_, diagnostics) = lex_text(text);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    crate::string::BRACE_SEARCH_STEPS.with(|steps| steps.get())
}

#[test]
fn many_open_braces_in_a_string_are_searched_once() {
    let small = brace_search_steps(&format!("\"{}\"", "{".repeat(2_000)));
    let large = brace_search_steps(&format!("\"{}\"", "{".repeat(4_000)));
    assert!(small <= 2_100, "{small}");
    assert!(large <= 2 * small + 100, "{small} then {large}");
}

#[test]
fn many_open_braces_in_a_backtick_string_are_searched_once() {
    let small = brace_search_steps(&format!("`\n{}\n`", "{".repeat(2_000)));
    let large = brace_search_steps(&format!("`\n{}\n`", "{".repeat(4_000)));
    assert!(small <= 2_100, "{small}");
    assert!(large <= 2 * small + 100, "{small} then {large}");
}
