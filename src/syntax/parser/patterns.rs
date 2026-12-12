use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::syntax::ast;
use crate::syntax::token::{StringSegment, TokenKind};

use super::{ParseResult, Parser, is_upper_name};

impl Parser<'_> {
    pub(super) fn parse_pattern(&mut self) -> ParseResult<ast::Pattern> {
        let token = self.peek().clone();
        let pattern = match &token.kind {
            TokenKind::Underscore => {
                self.advance();
                self.new_pattern(ast::PatternKind::Wildcard, token.span)
            }
            TokenKind::Integer(text) => {
                self.advance();
                self.new_pattern(ast::PatternKind::Integer(text.clone()), token.span)
            }
            TokenKind::Decimal(text) => {
                self.advance();
                self.new_pattern(ast::PatternKind::Decimal(text.clone()), token.span)
            }
            TokenKind::Float(_) => return Err(float_pattern_error(token.span)),
            TokenKind::String(segments) => {
                self.advance();
                let text = string_pattern_text(segments, token.span)?;
                self.new_pattern(ast::PatternKind::String(text), token.span)
            }
            TokenKind::True => {
                self.advance();
                self.new_pattern(ast::PatternKind::Boolean(true), token.span)
            }
            TokenKind::False => {
                self.advance();
                self.new_pattern(ast::PatternKind::Boolean(false), token.span)
            }
            TokenKind::Minus => {
                self.advance();
                let number = self.peek().clone();
                match &number.kind {
                    TokenKind::Integer(text) => {
                        self.advance();
                        self.new_pattern(
                            ast::PatternKind::Integer(format!("-{text}")),
                            token.span.to(number.span),
                        )
                    }
                    TokenKind::Decimal(text) => {
                        self.advance();
                        self.new_pattern(
                            ast::PatternKind::Decimal(format!("-{text}")),
                            token.span.to(number.span),
                        )
                    }
                    TokenKind::Float(_) => {
                        return Err(float_pattern_error(token.span.to(number.span)));
                    }
                    _ => return Err(self.expected("a number")),
                }
            }
            TokenKind::LeftParenthesis => {
                self.advance();
                let close = self.expect(TokenKind::RightParenthesis, "`)`")?;
                self.new_pattern(ast::PatternKind::Unit, token.span.to(close.span))
            }
            TokenKind::LeftBrace => {
                let (fields, rest) = self.parse_field_patterns()?;
                let span = token.span.to(self.previous_span());
                self.new_pattern(ast::PatternKind::AnonymousRecord { fields, rest }, span)
            }
            TokenKind::LeftBracket => return self.parse_array_pattern(),
            TokenKind::HashBrace => {
                return Err(Diagnostic::new(
                    "maps aren't destructured; read a key with `Map.get`",
                    token.span,
                ));
            }
            TokenKind::HashBracket => {
                return Err(Diagnostic::new(
                    "sets aren't destructured; use `Set.has` or `Set.to_array`",
                    token.span,
                ));
            }
            TokenKind::Identifier(name) => {
                let name = name.clone();
                self.advance();
                if is_upper_name(&name) {
                    return self.parse_constructor_pattern(name, token.span);
                }
                self.new_pattern(
                    ast::PatternKind::Binding(ast::Identifier {
                        name,
                        span: token.span,
                    }),
                    token.span,
                )
            }
            _ => return Err(self.expected("a pattern")),
        };
        Ok(pattern)
    }

    fn new_pattern(&mut self, kind: ast::PatternKind, span: Span) -> ast::Pattern {
        ast::Pattern {
            id: self.next_id(),
            kind,
            span,
        }
    }

    fn parse_constructor_pattern(
        &mut self,
        name: String,
        start: Span,
    ) -> ParseResult<ast::Pattern> {
        let name = ast::Identifier { name, span: start };
        let payload = if self.accept(TokenKind::LeftParenthesis).is_some() {
            let inner = self.parse_pattern()?;
            self.expect(TokenKind::RightParenthesis, "`)`")?;
            ast::PatternPayload::Positional(Box::new(inner))
        } else if self.at(TokenKind::LeftBrace) {
            let (fields, rest) = self.parse_field_patterns()?;
            ast::PatternPayload::Fields { fields, rest }
        } else {
            ast::PatternPayload::None
        };
        let span = start.to(self.previous_span());
        Ok(self.new_pattern(ast::PatternKind::Constructor { name, payload }, span))
    }

    fn parse_field_patterns(&mut self) -> ParseResult<(Vec<ast::FieldPattern>, bool)> {
        self.expect(TokenKind::LeftBrace, "`{`")?;
        let mut fields = Vec::new();
        let mut rest = false;
        while !self.at(TokenKind::RightBrace) {
            if self.accept(TokenKind::Ellipsis).is_some() {
                rest = true;
                if !self.at(TokenKind::RightBrace) {
                    return Err(self.expected("`}`"));
                }
                break;
            }
            fields.push(self.parse_field_pattern()?);
            if self.accept(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect(TokenKind::RightBrace, "`}`")?;
        Ok((fields, rest))
    }

    fn parse_field_pattern(&mut self) -> ParseResult<ast::FieldPattern> {
        let name = self.expect_identifier("a field name")?;
        if self.accept(TokenKind::Colon).is_some() {
            let pattern = self.parse_pattern()?;
            Ok(ast::FieldPattern { name, pattern })
        } else {
            let pattern = self.new_pattern(ast::PatternKind::Binding(name.clone()), name.span);
            Ok(ast::FieldPattern { name, pattern })
        }
    }

    fn parse_array_pattern(&mut self) -> ParseResult<ast::Pattern> {
        let open = self.expect(TokenKind::LeftBracket, "`[`")?;
        let mut items = Vec::new();
        let mut rest = None;
        while !self.at(TokenKind::RightBracket) {
            if self.at(TokenKind::Ellipsis) {
                rest = Some(self.parse_array_rest()?);
                break;
            }
            items.push(self.parse_pattern()?);
            if self.accept(TokenKind::Comma).is_none() {
                break;
            }
        }
        let close = self.expect(TokenKind::RightBracket, "`]`")?;
        Ok(self.new_pattern(
            ast::PatternKind::Array { items, rest },
            open.span.to(close.span),
        ))
    }

    fn parse_array_rest(&mut self) -> ParseResult<ast::ArrayRest> {
        self.expect(TokenKind::Ellipsis, "`...`")?;
        match self.peek().kind.clone() {
            TokenKind::Identifier(name) if !is_upper_name(&name) => {
                let span = self.advance().span;
                let identifier = ast::Identifier { name, span };
                let binding = self.new_pattern(ast::PatternKind::Binding(identifier), span);
                Ok(ast::ArrayRest::Bind(Box::new(binding)))
            }
            _ => Ok(ast::ArrayRest::Ignore),
        }
    }
}

fn string_pattern_text(segments: &[StringSegment], span: Span) -> ParseResult<String> {
    let mut text = String::new();
    for segment in segments {
        match segment {
            StringSegment::Literal(literal) => text.push_str(literal),
            StringSegment::Interpolation(_) => {
                return Err(Diagnostic::new("a string pattern can't interpolate", span));
            }
        }
    }
    Ok(text)
}

fn float_pattern_error(span: Span) -> Diagnostic {
    Diagnostic::new(
        "Float values can't be matched as literals; compare them with `<` or `==`",
        span,
    )
}
