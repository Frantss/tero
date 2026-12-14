use tero_ast::{Name, NodeId, NodeIdGen, Template, TemplatePart, Text, TextPart};
use tero_base::{Code, Diagnostic, FileKind, PathSegment, Span, StringLiteral, StringPart};
use tero_lexer::{Keyword, Punct, Token, TokenKind};
use tero_rules::RuleId;

pub const NESTING_LIMIT: usize = 64;

pub(crate) struct Abort;

pub(crate) type PResult<T> = Result<T, Abort>;

#[derive(Clone, Copy, Default)]
pub(crate) struct Flags {
    pub no_struct: bool,
    pub arrow_follows: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Mark {
    pos: usize,
    diagnostics: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trailing {
    Allowed,
    Forbidden,
}

pub(crate) struct Parser<'a> {
    pub kind: FileKind,
    tokens: &'a [Token],
    pub pos: usize,
    ids: &'a mut NodeIdGen,
    pub diagnostics: Vec<Diagnostic>,
    pub flags: Flags,
    pub in_machine: bool,
    pub in_step: bool,
    pub placeholders: u32,
    pub depth: usize,
    deepest: usize,
    pub unit_diagnostics: usize,
}

pub(crate) struct Chain {
    base: usize,
    links: usize,
    slack: isize,
}

pub(crate) const CONTEXTUAL_WORDS: [&str; 11] = [
    "after", "context", "final", "initial", "on", "reject", "set", "start", "state", "stay", "work",
];

pub(crate) fn is_contextual_word(text: &str) -> bool {
    CONTEXTUAL_WORDS.contains(&text)
}

pub(crate) fn keyword_rule(keyword: Keyword) -> RuleId {
    match keyword {
        Keyword::Test | Keyword::Integration | Keyword::Suite | Keyword::Check | Keyword::Any => {
            tero_rules::names::keyword::TEST_FILES
        }
        Keyword::Project | Keyword::Module => tero_rules::names::keyword::BUILD_FILES,
        _ => tero_rules::names::keyword::RESERVED,
    }
}

pub(crate) fn describe(token: &Token) -> String {
    match &token.kind {
        TokenKind::SnakeName(text) | TokenKind::PascalName(text) => format!("the name `{text}`"),
        TokenKind::Underscore => "`_`".to_string(),
        TokenKind::Keyword(keyword) => format!("the keyword `{}`", keyword.text()),
        TokenKind::Punct(punct) => format!("`{}`", punct_text(*punct)),
        TokenKind::Int { .. } => "an Int literal".to_string(),
        TokenKind::Float { .. } => "a Float literal".to_string(),
        TokenKind::Decimal(_) => "a Decimal literal".to_string(),
        TokenKind::String(_) => "a string".to_string(),
        TokenKind::Time(_) => "a time literal".to_string(),
        TokenKind::Eof => "the end of the file".to_string(),
    }
}

pub(crate) fn punct_text(punct: Punct) -> &'static str {
    match punct {
        Punct::Plus => "+",
        Punct::Minus => "-",
        Punct::Star => "*",
        Punct::Slash => "/",
        Punct::EqEq => "==",
        Punct::NotEq => "!=",
        Punct::Less => "<",
        Punct::LessEq => "<=",
        Punct::Greater => ">",
        Punct::GreaterEq => ">=",
        Punct::Eq => "=",
        Punct::FatArrow => "=>",
        Punct::Arrow => "->",
        Punct::PipeArrow => "|>",
        Punct::Percent => "%",
        Punct::Bar => "|",
        Punct::Dot => ".",
        Punct::DotDot => "..",
        Punct::DotDotEq => "..=",
        Punct::Ellipsis => "...",
        Punct::Comma => ",",
        Punct::Semicolon => ";",
        Punct::Colon => ":",
        Punct::LParen => "(",
        Punct::RParen => ")",
        Punct::LBrace => "{",
        Punct::RBrace => "}",
        Punct::LBracket => "[",
        Punct::RBracket => "]",
        Punct::HashBrace => "#{",
        Punct::HashBracket => "#[",
    }
}

impl<'a> Parser<'a> {
    pub(crate) fn new(kind: FileKind, tokens: &'a [Token], ids: &'a mut NodeIdGen) -> Parser<'a> {
        Parser {
            kind,
            tokens,
            pos: 0,
            ids,
            diagnostics: Vec::new(),
            flags: Flags::default(),
            in_machine: false,
            in_step: false,
            placeholders: 0,
            depth: 0,
            deepest: 0,
            unit_diagnostics: 0,
        }
    }

    pub(crate) fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        self.depth += 1;
        self.deepest = self.deepest.max(self.depth);
        let result = if self.depth > NESTING_LIMIT {
            Err(self.nesting_too_deep())
        } else {
            parse(self)
        };
        self.depth -= 1;
        result
    }

    pub(crate) fn measured<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> PResult<T>,
    ) -> PResult<(T, usize)> {
        let outer = std::mem::replace(&mut self.deepest, self.depth);
        let result = parse(self);
        let reached = self.deepest;
        self.deepest = outer.max(reached);
        result.map(|value| (value, reached - self.depth))
    }

    pub(crate) fn raise_to(&mut self, height: usize) -> PResult<()> {
        if height > NESTING_LIMIT {
            return Err(self.nesting_too_deep());
        }
        self.deepest = self.deepest.max(height);
        Ok(())
    }

    pub(crate) fn begin_chain(&self, left_reach: usize) -> Chain {
        Chain {
            base: self.depth,
            links: 0,
            slack: left_reach as isize,
        }
    }

    pub(crate) fn extend_chain(&mut self, chain: &mut Chain, right_reach: usize) -> PResult<()> {
        chain.links += 1;
        chain.slack = chain
            .slack
            .max(right_reach as isize + 1 - chain.links as isize);
        self.raise_to(chain.base + chain.links + chain.slack as usize)
    }

    fn nesting_too_deep(&mut self) -> Abort {
        let reported = self.diagnostics[self.unit_diagnostics..]
            .iter()
            .any(|diagnostic| matches!(diagnostic.code, Code::Unsupported(_)));
        if reported {
            return Abort;
        }
        let span = self.peek().span;
        self.diagnostics.push(Diagnostic::unsupported(
            tero_rules::notation::GRAMMAR,
            span,
            &format!("a construct nested more than {NESTING_LIMIT} levels deep"),
        ));
        Abort
    }

    pub(crate) fn nth(&self, offset: usize) -> &'a Token {
        let tokens: &'a [Token] = self.tokens;
        tokens
            .get(self.pos + offset)
            .unwrap_or_else(|| tokens.last().expect("the token list ends with Eof"))
    }

    pub(crate) fn peek(&self) -> &'a Token {
        self.nth(0)
    }

    pub(crate) fn previous(&self) -> &'a Token {
        let tokens: &'a [Token] = self.tokens;
        tokens
            .get(self.pos.saturating_sub(1))
            .unwrap_or_else(|| tokens.last().expect("the token list ends with Eof"))
    }

    pub(crate) fn token_at(&self, index: usize) -> &'a Token {
        let tokens: &'a [Token] = self.tokens;
        tokens
            .get(index)
            .unwrap_or_else(|| tokens.last().expect("the token list ends with Eof"))
    }

    pub(crate) fn at_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }

    pub(crate) fn bump(&mut self) -> &'a Token {
        let token = self.peek();
        if !matches!(token.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        token
    }

    pub(crate) fn nth_is_punct(&self, offset: usize, punct: Punct) -> bool {
        self.nth(offset).kind == TokenKind::Punct(punct)
    }

    pub(crate) fn at_punct(&self, punct: Punct) -> bool {
        self.nth_is_punct(0, punct)
    }

    pub(crate) fn nth_is_keyword(&self, offset: usize, keyword: Keyword) -> bool {
        self.nth(offset).kind == TokenKind::Keyword(keyword)
    }

    pub(crate) fn at_keyword(&self, keyword: Keyword) -> bool {
        self.nth_is_keyword(0, keyword)
    }

    pub(crate) fn nth_is_word(&self, offset: usize, word: &str) -> bool {
        matches!(&self.nth(offset).kind, TokenKind::SnakeName(text) if text == word)
    }

    pub(crate) fn at_word(&self, word: &str) -> bool {
        self.nth_is_word(0, word)
    }

    pub(crate) fn eat_punct(&mut self, punct: Punct) -> Option<&'a Token> {
        if self.at_punct(punct) {
            Some(self.bump())
        } else {
            None
        }
    }

    pub(crate) fn eat_keyword(&mut self, keyword: Keyword) -> Option<&'a Token> {
        if self.at_keyword(keyword) {
            Some(self.bump())
        } else {
            None
        }
    }

    pub(crate) fn fresh(&mut self) -> NodeId {
        self.ids.fresh()
    }

    pub(crate) fn name_from(&mut self, token: &Token, text: &str) -> Name {
        Name {
            id: self.fresh(),
            text: text.to_string(),
            span: token.span,
        }
    }

    pub(crate) fn span_from(&self, start: Span) -> Span {
        start.to(self.previous().span)
    }

    pub(crate) fn mark(&self) -> Mark {
        Mark {
            pos: self.pos,
            diagnostics: self.diagnostics.len(),
        }
    }

    pub(crate) fn speculate<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> PResult<T>,
    ) -> PResult<Option<T>> {
        let mark = self.mark();
        match parse(self) {
            Ok(value) => Ok(Some(value)),
            Err(abort) => {
                let limit_hit = self.diagnostics[self.unit_diagnostics..]
                    .iter()
                    .any(|diagnostic| matches!(diagnostic.code, Code::Unsupported(_)));
                if limit_hit {
                    return Err(abort);
                }
                self.rewind(mark);
                Ok(None)
            }
        }
    }

    pub(crate) fn rewind(&mut self, mark: Mark) {
        self.pos = mark.pos;
        self.diagnostics.truncate(mark.diagnostics);
    }

    pub(crate) fn soft(&mut self, rule: RuleId, span: Span, message: impl Into<String>) {
        let diagnostic = if rule == tero_rules::notation::GRAMMAR {
            Diagnostic::syntax(None, span, message)
        } else {
            Diagnostic::rule(rule, span, message)
        };
        self.diagnostics.push(diagnostic);
    }

    pub(crate) fn soft_syntax(&mut self, form: RuleId, span: Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::syntax(Some(form), span, message));
    }

    pub(crate) fn error(&mut self, rule: RuleId, span: Span, message: impl Into<String>) -> Abort {
        self.soft(rule, span, message);
        Abort
    }

    pub(crate) fn soft_undecided(&mut self, rule: RuleId, span: Span, construct: &str) {
        self.diagnostics
            .push(Diagnostic::undecided(rule, span, construct));
    }

    pub(crate) fn error_undecided(&mut self, rule: RuleId, span: Span, construct: &str) -> Abort {
        self.soft_undecided(rule, span, construct);
        Abort
    }

    pub(crate) fn unexpected(&mut self, rule: RuleId, expected: &str) -> Abort {
        let token = self.peek();
        let message = format!("expected {expected}, found {}", describe(token));
        let span = if matches!(token.kind, TokenKind::Eof) && self.pos > 0 {
            self.previous().span
        } else {
            token.span
        };
        self.soft_syntax(rule, span, message);
        Abort
    }

    pub(crate) fn expect_punct(
        &mut self,
        punct: Punct,
        rule: RuleId,
        expected: &str,
    ) -> PResult<&'a Token> {
        match self.eat_punct(punct) {
            Some(token) => Ok(token),
            None => Err(self.unexpected(rule, expected)),
        }
    }

    pub(crate) fn expect_keyword(
        &mut self,
        keyword: Keyword,
        rule: RuleId,
        expected: &str,
    ) -> PResult<&'a Token> {
        match self.eat_keyword(keyword) {
            Some(token) => Ok(token),
            None => Err(self.unexpected(rule, expected)),
        }
    }

    pub(crate) fn expect_terminator(&mut self, rule: RuleId, what: &str) -> PResult<&'a Token> {
        if let Some(token) = self.eat_punct(Punct::Semicolon) {
            return Ok(token);
        }
        let found = describe(self.peek());
        let span = self.previous().span;
        Err(self.error(
            rule,
            span,
            format!("expected `;` after {what}, found {found}"),
        ))
    }

    pub(crate) fn expect_name(&mut self, expected: &str, rule: RuleId) -> PResult<Name> {
        let token = self.peek();
        match &token.kind {
            TokenKind::SnakeName(text) | TokenKind::PascalName(text) => {
                self.bump();
                Ok(self.name_from(token, text))
            }
            TokenKind::Keyword(keyword) => Err(self.error(
                keyword_rule(*keyword),
                token.span,
                format!("the keyword `{}` can't be used as a name", keyword.text()),
            )),
            TokenKind::Underscore => Err(self.error(
                tero_rules::lexical::name::WILDCARD,
                token.span,
                "`_` is not a name: it can't be bound or read here".to_string(),
            )),
            _ => Err(self.unexpected(rule, expected)),
        }
    }

    fn segment_name(&mut self, file: tero_base::FileId, segment: &PathSegment) -> Name {
        Name {
            id: self.fresh(),
            text: segment.text.clone(),
            span: Span::new(file, segment.start, segment.end),
        }
    }

    pub(crate) fn text_from(&mut self, literal: &StringLiteral, span: Span) -> Text {
        let mut parts = Vec::new();
        for part in &literal.parts {
            match part {
                StringPart::Text(text) => parts.push(TextPart::Text(text.clone())),
                StringPart::Interpolation { path, start, end } => {
                    let root = self.segment_name(span.file, &path[0]);
                    let fields = path[1..]
                        .iter()
                        .map(|segment| self.segment_name(span.file, segment))
                        .collect();
                    parts.push(TextPart::Interpolation {
                        root,
                        fields,
                        span: Span::new(span.file, *start, *end),
                    });
                }
            }
        }
        Text {
            parts,
            multi_line: literal.multi_line,
            span,
        }
    }

    pub(crate) fn template_from(&mut self, literal: &StringLiteral, span: Span) -> Template {
        let mut parts = Vec::new();
        let mut after_placeholder = false;
        for part in &literal.parts {
            match part {
                StringPart::Text(text) => {
                    parts.push(TemplatePart::Text(text.clone()));
                    after_placeholder = false;
                }
                StringPart::Interpolation { path, start, end } => {
                    let placeholder_span = Span::new(span.file, *start, *end);
                    if path.len() != 1 {
                        self.soft(
                            tero_rules::matching::template::BINDS,
                            placeholder_span,
                            "a placeholder in a string pattern binds one name, not a field path",
                        );
                    }
                    if after_placeholder {
                        self.soft(
                            tero_rules::matching::template::SEPARATED,
                            placeholder_span,
                            "two placeholders in a string pattern need literal text between them",
                        );
                    }
                    let name = self.segment_name(span.file, &path[0]);
                    parts.push(TemplatePart::Placeholder(name));
                    after_placeholder = true;
                }
            }
        }
        Template { parts, span }
    }

    pub(crate) fn expect_field_name(&mut self, expected: &str, rule: RuleId) -> PResult<Name> {
        let token = self.peek();
        if let TokenKind::Keyword(keyword) = &token.kind {
            return Err(self.error_undecided(
                tero_rules::names::keyword::AFTER_DOT,
                token.span,
                &format!(
                    "the keyword `{}` as a field or operation name",
                    keyword.text()
                ),
            ));
        }
        self.expect_name(expected, rule)
    }

    pub(crate) fn check_binder(&mut self, name: &Name) {
        if self.in_machine && is_contextual_word(&name.text) {
            self.soft(
                tero_rules::names::keyword::CONTEXTUAL_INSIDE,
                name.span,
                format!(
                    "`{}` is a keyword inside a machine and can't be bound as a name there",
                    name.text
                ),
            );
        }
    }

    pub(crate) fn with_flags<T>(
        &mut self,
        flags: Flags,
        parse: impl FnOnce(&mut Self) -> PResult<T>,
    ) -> PResult<T> {
        let saved = self.flags;
        self.flags = flags;
        let result = parse(self);
        self.flags = saved;
        result
    }

    pub(crate) fn parse_list<T>(
        &mut self,
        close: Punct,
        trailing: Trailing,
        mut item: impl FnMut(&mut Self) -> PResult<T>,
    ) -> PResult<(Vec<T>, &'a Token)> {
        let mut items = Vec::new();
        let mut last_comma: Option<&'a Token> = None;
        let open_line = self.previous().line;
        let saved = self.flags;
        self.flags = Flags::default();
        let outcome = loop {
            if self.at_punct(close) {
                break Ok(());
            }
            match item(self) {
                Ok(value) => items.push(value),
                Err(abort) => break Err(abort),
            }
            if let Some(comma) = self.eat_punct(Punct::Comma) {
                last_comma = Some(comma);
                continue;
            }
            last_comma = None;
            if self.at_punct(close) {
                break Ok(());
            }
            break Err(self.missing_separator(close));
        };
        self.flags = saved;
        outcome?;
        let close_token = self.bump();
        if !items.is_empty() {
            let behind = if last_comma.is_some() { 3 } else { 2 };
            let last_item = self.token_at(self.pos.saturating_sub(behind));
            let multi_line = close_token.line > last_item.end_line;
            if multi_line && last_comma.is_none() && trailing == Trailing::Allowed {
                self.soft(
                    tero_rules::lexical::comma::MULTI_LINE,
                    last_item.span,
                    "a list that spans several lines ends every item with `,`, the last one included",
                );
            } else if let Some(comma) = last_comma
                && (trailing == Trailing::Forbidden || !multi_line)
            {
                let spans_lines = close_token.line > open_line;
                if !spans_lines {
                    self.soft(
                        tero_rules::lexical::comma::ONE_LINE,
                        comma.span,
                        "a list on one line has no trailing comma",
                    );
                } else if trailing == Trailing::Forbidden {
                    self.soft(
                        tero_rules::notation::GRAMMAR,
                        comma.span,
                        "the grammar of this list has no trailing comma, even when the list spans several lines",
                    );
                } else {
                    self.soft(
                        tero_rules::lexical::comma::ONE_LINE,
                        comma.span,
                        "the closing bracket stands on the line of the last item, so the list ends there like a one-line list, which has no trailing comma",
                    );
                }
            }
        }
        Ok((items, close_token))
    }

    fn missing_separator(&mut self, close: Punct) -> Abort {
        let current = self.peek();
        let previous = self.previous();
        let found = describe(current);
        let expected = format!("`,` or `{}`", punct_text(close));
        if current.line > previous.end_line {
            self.error(
                tero_rules::lexical::comma::MULTI_LINE,
                previous.span,
                format!("a list that spans several lines ends every item with `,`: expected {expected}, found {found}"),
            )
        } else {
            self.error(
                tero_rules::notation::GRAMMAR,
                current.span,
                format!("expected {expected}, found {found}"),
            )
        }
    }

    pub(crate) fn scan_unit_end(&self, start: usize, ends_at_close_brace: bool) -> usize {
        let mut depth: usize = 0;
        let mut index = start;
        loop {
            let token = self.token_at(index);
            match &token.kind {
                TokenKind::Eof => return index,
                TokenKind::Punct(
                    Punct::LParen
                    | Punct::LBracket
                    | Punct::LBrace
                    | Punct::HashBrace
                    | Punct::HashBracket,
                ) => depth += 1,
                TokenKind::Punct(Punct::RParen | Punct::RBracket | Punct::RBrace) => {
                    if depth == 0 {
                        return index;
                    }
                    depth -= 1;
                    if depth == 0
                        && ends_at_close_brace
                        && token.kind == TokenKind::Punct(Punct::RBrace)
                        && self.token_at(index + 1).kind != TokenKind::Punct(Punct::LBrace)
                    {
                        return index + 1;
                    }
                }
                TokenKind::Punct(Punct::Semicolon) if depth == 0 => return index + 1,
                _ => {}
            }
            index += 1;
        }
    }

    pub(crate) fn starts_on_new_line(&self) -> bool {
        self.pos > 0 && self.peek().line > self.previous().end_line
    }

    pub(crate) fn recover_unit(&mut self, start: usize, ends_at_close_brace: bool) {
        let end = self.scan_unit_end(start, ends_at_close_brace);
        let target = end.max(self.pos);
        self.pos = target;
        if self.pos == start && !self.at_eof() {
            self.bump();
        }
    }
}
