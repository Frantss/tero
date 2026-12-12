use crate::diagnostic::Diagnostic;
use crate::syntax::ast;
use crate::syntax::token::TokenKind;

use super::{ParseResult, Parser};

impl Parser<'_> {
    pub(super) fn parse_block(&mut self) -> ParseResult<ast::Block> {
        let open = self.expect(TokenKind::LeftBrace, "`{`")?;
        let mut statements = Vec::new();
        while !self.at(TokenKind::RightBrace) {
            if self.at(TokenKind::EndOfFile) {
                return Err(self.expected("`}`"));
            }
            statements.push(self.parse_statement()?);
        }
        let close = self.expect(TokenKind::RightBrace, "`}`")?;
        Ok(ast::Block {
            id: self.next_id(),
            statements,
            span: open.span.to(close.span),
        })
    }

    fn parse_statement(&mut self) -> ParseResult<ast::Statement> {
        match self.peek().kind {
            TokenKind::Let => self
                .parse_let_statement()
                .map(|statement| ast::Statement::Let(Box::new(statement))),
            TokenKind::Return => self.parse_return_statement().map(ast::Statement::Return),
            TokenKind::With => self.parse_with_statement(),
            TokenKind::LeftBrace => self.parse_brace_statement(),
            _ => {
                let expression = self.parse_expression()?;
                let semicolon = self.expect_semicolon("statement")?;
                Ok(ast::Statement::Expression(ast::ExpressionStatement {
                    id: self.next_id(),
                    span: expression.span.to(semicolon.span),
                    expression,
                }))
            }
        }
    }

    pub(super) fn parse_let_statement(&mut self) -> ParseResult<ast::LetStatement> {
        let keyword = self.expect(TokenKind::Let, "`let`")?;
        let pattern = self.parse_pattern()?;
        let annotation = if self.accept(TokenKind::Colon).is_some() {
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(TokenKind::Equals, "`=`")?;
        let value = self.parse_expression()?;
        let semicolon = self.expect_semicolon("statement")?;
        Ok(ast::LetStatement {
            id: self.next_id(),
            pattern,
            annotation,
            value,
            span: keyword.span.to(semicolon.span),
        })
    }

    fn parse_return_statement(&mut self) -> ParseResult<ast::ReturnStatement> {
        let keyword = self.expect(TokenKind::Return, "`return`")?;
        let value = self.parse_expression()?;
        let semicolon = self.expect_semicolon("statement")?;
        if !self.at(TokenKind::RightBrace) {
            return Err(Diagnostic::new(
                "`return` must be the last statement of its block",
                keyword.span.to(semicolon.span),
            ));
        }
        Ok(ast::ReturnStatement {
            id: self.next_id(),
            value,
            span: keyword.span.to(semicolon.span),
        })
    }

    fn parse_with_statement(&mut self) -> ParseResult<ast::Statement> {
        let keyword = self.expect(TokenKind::With, "`with`")?;
        let handler = self.parse_handler_application()?;
        if let Some(semicolon) = self.accept(TokenKind::Semicolon) {
            return Ok(ast::Statement::With(ast::WithStatement {
                id: self.next_id(),
                handler,
                span: keyword.span.to(semicolon.span),
            }));
        }
        let expression = self.parse_with_expression_after(keyword.span, handler)?;
        let semicolon = self.expect_semicolon("statement")?;
        Ok(ast::Statement::Expression(ast::ExpressionStatement {
            id: self.next_id(),
            span: expression.span.to(semicolon.span),
            expression,
        }))
    }

    fn parse_brace_statement(&mut self) -> ParseResult<ast::Statement> {
        if !self.brace_starts_record() {
            return Err(Diagnostic::new(
                "a bare block is not a value; use `with h() { ... }` to limit a handler",
                self.peek().span,
            ));
        }
        let expression = self.parse_expression()?;
        let semicolon = self.expect_semicolon("statement")?;
        Ok(ast::Statement::Expression(ast::ExpressionStatement {
            id: self.next_id(),
            span: expression.span.to(semicolon.span),
            expression,
        }))
    }

    fn brace_starts_record(&self) -> bool {
        match &self.peek_nth(1).kind {
            TokenKind::RightBrace | TokenKind::Ellipsis => true,
            TokenKind::Identifier(_) => matches!(
                self.peek_nth(2).kind,
                TokenKind::Colon | TokenKind::Comma | TokenKind::RightBrace
            ),
            _ => false,
        }
    }
}
