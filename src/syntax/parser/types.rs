use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::syntax::ast;
use crate::syntax::token::TokenKind;

use super::{ParseResult, Parser};

impl Parser<'_> {
    pub(super) fn parse_type(&mut self) -> ParseResult<ast::TypeExpression> {
        if self.at(TokenKind::LeftBrace) {
            return Err(Diagnostic::new(
                "an anonymous record type can't appear in parameters or return types; declare a named type",
                self.peek().span,
            ));
        }
        if self.at(TokenKind::LeftParenthesis) {
            let function = self.parse_function_type()?;
            Ok(ast::TypeExpression {
                span: function.span,
                kind: ast::TypeExpressionKind::Function(function),
            })
        } else {
            self.parse_named_type()
        }
    }

    pub(super) fn parse_named_type(&mut self) -> ParseResult<ast::TypeExpression> {
        let name = self.expect_identifier("a type name")?;
        if self.at(TokenKind::Less) {
            let arguments = self.parse_type_arguments()?;
            let span = name.span.to(self.previous_span());
            Ok(ast::TypeExpression {
                kind: ast::TypeExpressionKind::Named { name, arguments },
                span,
            })
        } else {
            Ok(ast::TypeExpression {
                span: name.span,
                kind: ast::TypeExpressionKind::Named {
                    name,
                    arguments: Vec::new(),
                },
            })
        }
    }

    pub(super) fn parse_type_arguments(&mut self) -> ParseResult<Vec<ast::TypeArgumentExpression>> {
        self.expect(TokenKind::Less, "`<`")?;
        if self.at(TokenKind::Greater) {
            return Err(self.expected("a type argument"));
        }
        let arguments = self.parse_comma_list(TokenKind::Greater, Parser::parse_type_argument)?;
        self.expect(TokenKind::Greater, "`>`")?;
        Ok(arguments)
    }

    pub(super) fn parse_type_argument(&mut self) -> ParseResult<ast::TypeArgumentExpression> {
        if self.at(TokenKind::LeftBracket) {
            let (effects, span) = self.parse_effect_list()?;
            Ok(ast::TypeArgumentExpression::Effects(effects, span))
        } else {
            Ok(ast::TypeArgumentExpression::Type(self.parse_type()?))
        }
    }

    pub(super) fn parse_effect_list(&mut self) -> ParseResult<(Vec<ast::EffectReference>, Span)> {
        let open = self.expect(TokenKind::LeftBracket, "`[`")?;
        let effects =
            self.parse_comma_list(TokenKind::RightBracket, Parser::parse_effect_reference)?;
        let close = self.expect(TokenKind::RightBracket, "`]`")?;
        Ok((effects, open.span.to(close.span)))
    }

    pub(super) fn parse_effect_reference(&mut self) -> ParseResult<ast::EffectReference> {
        let name = self.expect_identifier("an effect name")?;
        let arguments = if self.at(TokenKind::Less) {
            self.parse_type_arguments()?
        } else {
            Vec::new()
        };
        let span = if arguments.is_empty() {
            name.span
        } else {
            name.span.to(self.previous_span())
        };
        Ok(ast::EffectReference {
            name,
            arguments,
            span,
        })
    }

    pub(super) fn parse_function_type(&mut self) -> ParseResult<ast::FunctionTypeExpression> {
        let open = self.expect(TokenKind::LeftParenthesis, "`(`")?;
        let parameters = self.parse_comma_list(TokenKind::RightParenthesis, Parser::parse_type)?;
        self.expect(TokenKind::RightParenthesis, "`)`")?;
        let needs = if self.at(TokenKind::Needs) {
            Some(self.parse_needs()?)
        } else {
            None
        };
        self.expect(TokenKind::Arrow, "`->`")?;
        let result = self.parse_type()?;
        Ok(ast::FunctionTypeExpression {
            span: open.span.to(result.span),
            parameters,
            needs,
            result: Box::new(result),
        })
    }

    pub(super) fn parse_needs(&mut self) -> ParseResult<ast::Needs> {
        let keyword = self.expect(TokenKind::Needs, "`needs`")?;
        self.expect(TokenKind::LeftBracket, "`[`")?;
        if self.at(TokenKind::RightBracket) {
            return Err(Diagnostic::new(
                "a function without effects leaves out `needs`",
                keyword.span.to(self.peek().span),
            ));
        }
        let effects =
            self.parse_comma_list(TokenKind::RightBracket, Parser::parse_effect_reference)?;
        let close = self.expect(TokenKind::RightBracket, "`]`")?;
        Ok(ast::Needs {
            effects,
            span: keyword.span.to(close.span),
        })
    }

    pub(super) fn parse_type_parameters(&mut self) -> ParseResult<Vec<ast::TypeParameter>> {
        self.expect(TokenKind::Less, "`<`")?;
        if self.at(TokenKind::Greater) {
            return Err(self.expected("a type parameter"));
        }
        let parameters = self.parse_comma_list(TokenKind::Greater, Parser::parse_type_parameter)?;
        self.expect(TokenKind::Greater, "`>`")?;
        Ok(parameters)
    }

    pub(super) fn parse_type_parameter(&mut self) -> ParseResult<ast::TypeParameter> {
        let name = self.expect_identifier("a type parameter")?;
        let constraint = if self.accept(TokenKind::Colon).is_some() {
            if self.at(TokenKind::LeftBrace) {
                Some(ast::ConstraintExpression::Shape(
                    self.parse_field_declarations()?,
                ))
            } else {
                Some(ast::ConstraintExpression::Named(
                    self.expect_identifier("a constraint name")?,
                ))
            }
        } else {
            None
        };
        let span = name.span.to(self.previous_span());
        Ok(ast::TypeParameter {
            id: self.next_id(),
            name,
            constraint,
            span,
        })
    }

    pub(super) fn parse_field_declarations(&mut self) -> ParseResult<Vec<ast::FieldDeclaration>> {
        self.expect(TokenKind::LeftBrace, "`{`")?;
        if self.at(TokenKind::RightBrace) {
            return Err(self.expected("a field"));
        }
        let fields =
            self.parse_comma_list(TokenKind::RightBrace, Parser::parse_field_declaration)?;
        self.expect(TokenKind::RightBrace, "`}`")?;
        Ok(fields)
    }

    pub(super) fn parse_field_declaration(&mut self) -> ParseResult<ast::FieldDeclaration> {
        let name = self.expect_identifier("a field name")?;
        self.expect(TokenKind::Colon, "`:`")?;
        let field_type = self.parse_type()?;
        Ok(ast::FieldDeclaration {
            span: name.span.to(field_type.span),
            name,
            field_type,
        })
    }
}
