use super::{ParseResult, Parser};
use crate::diagnostic::Diagnostic;
use crate::syntax::ast::{EffectReference, TypeExpression};
use crate::syntax::token::TokenKind;

impl Parser {
    pub(super) fn parse_type(&mut self) -> ParseResult<TypeExpression> {
        let name = self.expect_identifier("a type name")?;
        let arguments = self.parse_optional_type_arguments()?;
        let span = self.span_from(name.span);
        Ok(TypeExpression {
            name,
            arguments,
            span,
        })
    }

    pub(super) fn parse_optional_type_arguments(&mut self) -> ParseResult<Vec<TypeExpression>> {
        if self.accept(&TokenKind::Less) {
            self.parse_separated(TokenKind::Greater, Parser::parse_type)
        } else {
            Ok(Vec::new())
        }
    }

    pub(super) fn parse_effect_reference(&mut self) -> ParseResult<EffectReference> {
        let name = self.expect_identifier("an effect name")?;
        let arguments = self.parse_optional_type_arguments()?;
        let span = self.span_from(name.span);
        Ok(EffectReference {
            name,
            arguments,
            span,
        })
    }

    pub(super) fn parse_needs(&mut self, owner: &str) -> ParseResult<Vec<EffectReference>> {
        if !self.check(&TokenKind::Needs) {
            return Ok(Vec::new());
        }
        let start = self.advance().span;
        self.expect(TokenKind::LeftBracket)?;
        let effects =
            self.parse_separated(TokenKind::RightBracket, Parser::parse_effect_reference)?;
        if effects.is_empty() {
            return Err(Diagnostic::new(
                format!("{owner} without effects leaves out `needs`"),
                self.span_from(start),
            ));
        }
        Ok(effects)
    }
}
