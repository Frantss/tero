use super::{ParseResult, Parser, is_constructor_name, plain_text};
use crate::diagnostic::Diagnostic;
use crate::syntax::ast::{FieldPattern, Identifier, Pattern, PatternKind};
use crate::syntax::token::TokenKind;

impl Parser {
    pub(super) fn parse_pattern(&mut self) -> ParseResult<Pattern> {
        let token = self.current().clone();
        let kind = match token.kind {
            TokenKind::Underscore => self.simple_pattern(PatternKind::Wildcard),
            TokenKind::Integer(value) => self.simple_pattern(PatternKind::Integer(value)),
            TokenKind::True => self.simple_pattern(PatternKind::Boolean(true)),
            TokenKind::False => self.simple_pattern(PatternKind::Boolean(false)),
            TokenKind::Text(segments) => {
                let text = plain_text(&segments).ok_or_else(|| {
                    Diagnostic::new("a text pattern cannot contain interpolation", token.span)
                })?;
                self.simple_pattern(PatternKind::Text(text))
            }
            TokenKind::LeftParenthesis => {
                self.advance();
                self.expect_described(
                    TokenKind::RightParenthesis,
                    "`)` to make the unit pattern `()`",
                )?;
                PatternKind::Unit
            }
            TokenKind::Identifier(name) if is_constructor_name(&name) => {
                self.advance();
                self.parse_constructor_pattern(Identifier {
                    name,
                    span: token.span,
                })?
            }
            TokenKind::Identifier(name) => self.simple_pattern(PatternKind::Binding(name)),
            _ => return Err(self.unexpected("a pattern")),
        };
        Ok(Pattern {
            id: self.fresh_id(),
            kind,
            span: self.span_from(token.span),
        })
    }

    fn simple_pattern(&mut self, kind: PatternKind) -> PatternKind {
        self.advance();
        kind
    }

    fn parse_constructor_pattern(&mut self, constructor: Identifier) -> ParseResult<PatternKind> {
        if self.accept(&TokenKind::LeftParenthesis) {
            let argument = Box::new(self.parse_pattern()?);
            self.expect(TokenKind::RightParenthesis)?;
            return Ok(PatternKind::Positional {
                constructor,
                argument,
            });
        }
        if !self.accept(&TokenKind::LeftBrace) {
            return Ok(PatternKind::Constructor {
                constructor,
                fields: Vec::new(),
                rest: false,
            });
        }
        let mut fields = Vec::new();
        let mut rest = false;
        while !self.check(&TokenKind::RightBrace) {
            if self.accept(&TokenKind::DotDot) {
                rest = true;
                self.accept(&TokenKind::Comma);
                break;
            }
            fields.push(self.parse_field_pattern()?);
            if !self.accept(&TokenKind::Comma) {
                break;
            }
        }
        self.expect_described(TokenKind::RightBrace, "`}` (`..` must come last)")?;
        Ok(PatternKind::Constructor {
            constructor,
            fields,
            rest,
        })
    }

    fn parse_field_pattern(&mut self) -> ParseResult<FieldPattern> {
        let name = self.expect_identifier("a field name or `..`")?;
        let pattern = if self.accept(&TokenKind::Colon) {
            self.parse_pattern()?
        } else {
            Pattern {
                id: self.fresh_id(),
                kind: PatternKind::Binding(name.name.clone()),
                span: name.span,
            }
        };
        Ok(FieldPattern { name, pattern })
    }
}
