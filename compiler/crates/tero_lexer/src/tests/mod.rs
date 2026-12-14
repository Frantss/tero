mod conformance;
mod names;
mod numbers;
mod punctuation;
mod strings;
mod time;
mod trivia;

use tero_base::{Code, Diagnostic, Diagnostics, FileKind, Origin, SourceMap};
use tero_rules::RuleId;

use crate::{Token, TokenKind, lex};

pub(crate) fn lex_as(text: &str, kind: FileKind) -> (Vec<Token>, Vec<Diagnostic>) {
    let mut map = SourceMap::default();
    let id = map.add("example.tero", text, kind, Origin::User);
    let mut diagnostics = Diagnostics::new();
    let tokens = lex(map.get(id), &mut diagnostics);
    (tokens, diagnostics.into_vec())
}

pub(crate) fn lex_text(text: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    lex_as(text, FileKind::Source)
}

pub(crate) fn kinds(text: &str) -> Vec<TokenKind> {
    let (tokens, diagnostics) = lex_text(text);
    assert!(
        diagnostics.is_empty(),
        "unexpected diagnostics for {text:?}: {diagnostics:?}"
    );
    let mut kinds: Vec<TokenKind> = tokens.into_iter().map(|token| token.kind).collect();
    assert_eq!(kinds.pop(), Some(TokenKind::Eof));
    kinds
}

pub(crate) fn single_kind(text: &str) -> TokenKind {
    let mut kinds = kinds(text);
    assert_eq!(kinds.len(), 1, "expected one token for {text:?}: {kinds:?}");
    kinds.remove(0)
}

pub(crate) fn rejection(text: &str) -> Diagnostic {
    let (_, mut diagnostics) = lex_text(text);
    assert_eq!(
        diagnostics.len(),
        1,
        "expected exactly one diagnostic for {text:?}: {diagnostics:?}"
    );
    diagnostics.remove(0)
}

pub(crate) fn rejected_with(text: &str, rule: RuleId) -> Diagnostic {
    let diagnostic = rejection(text);
    assert_eq!(
        diagnostic.code,
        Code::Rule(rule),
        "wrong rule for {text:?}: {diagnostic:?}"
    );
    diagnostic
}

pub(crate) fn undecided_with(text: &str, rule: RuleId) -> Diagnostic {
    let diagnostic = rejection(text);
    assert_eq!(
        diagnostic.code,
        Code::Undecided(rule),
        "wrong rule for {text:?}: {diagnostic:?}"
    );
    diagnostic
}

pub(crate) fn covered<'a>(text: &'a str, diagnostic: &Diagnostic) -> &'a str {
    &text[diagnostic.span.start as usize..diagnostic.span.end as usize]
}
