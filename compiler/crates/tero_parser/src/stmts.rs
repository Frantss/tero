use tero_ast::{Block, Body, ExprKind, LetStmt, Stmt};
use tero_lexer::{Keyword, Punct, Token, TokenKind};

use crate::parser::{Flags, PResult, Parser};

impl<'a> Parser<'a> {
    pub(crate) fn parse_statement_list<T>(
        &mut self,
        mut parse: impl FnMut(&mut Self) -> PResult<T>,
    ) -> PResult<(Vec<T>, &'a Token)> {
        let mut statements = Vec::new();
        let saved = self.flags;
        self.flags = Flags::default();
        let outcome = loop {
            if self.at_punct(Punct::RBrace) {
                break Ok(());
            }
            if self.at_eof() {
                break Err(self.unexpected(tero_rules::notation::GRAMMAR, "`}` to close the block"));
            }
            let start = self.pos;
            match parse(self) {
                Ok(statement) => statements.push(statement),
                Err(_) => {
                    let resumes = self.pos > start
                        && self.starts_on_new_line()
                        && matches!(
                            self.peek().kind,
                            TokenKind::Keyword(
                                Keyword::Let | Keyword::Return | Keyword::With | Keyword::Fail
                            )
                        );
                    if !resumes {
                        self.recover_unit(start, false);
                    }
                }
            }
        };
        self.flags = saved;
        outcome?;
        let close = self.bump();
        Ok((statements, close))
    }

    pub(crate) fn parse_block(&mut self) -> PResult<Block> {
        self.nested(|parser| parser.parse_block_form())
    }

    fn parse_block_form(&mut self) -> PResult<Block> {
        let open = self.expect_punct(
            Punct::LBrace,
            tero_rules::notation::GRAMMAR,
            "`{` to open a block",
        )?;
        let diagnostics_before = self.diagnostics.len();
        let (statements, close) = self.parse_statement_list(|parser| parser.parse_statement())?;
        let span = open.span.to(close.span);
        if statements.is_empty() && self.diagnostics.len() == diagnostics_before {
            self.soft(
                tero_rules::bindings::block::EMPTY,
                span,
                "a block has at least one statement: write `()` for a Unit arm",
            );
        }
        Ok(Block { statements, span })
    }

    pub(crate) fn parse_statement(&mut self) -> PResult<Stmt> {
        let token = self.peek();
        match &token.kind {
            TokenKind::Keyword(Keyword::Let) => Ok(Stmt::Let(self.parse_let_statement()?)),
            TokenKind::Keyword(Keyword::With) => self.parse_with_statement(),
            TokenKind::Keyword(Keyword::Return) => {
                self.bump();
                if self.at_punct(Punct::Semicolon) {
                    return Err(self
                        .unexpected(tero_rules::bindings::block::VALUE, "a value after `return`"));
                }
                let value = self.parse_expression()?;
                self.expect_terminator(
                    tero_rules::lexical::end::SEMICOLON,
                    "the return statement",
                )?;
                Ok(Stmt::Return {
                    value,
                    span: self.span_from(token.span),
                })
            }
            TokenKind::Keyword(Keyword::Fail) => {
                self.bump();
                let value = self.parse_expression()?;
                self.expect_terminator(tero_rules::lexical::end::SEMICOLON, "the fail statement")?;
                Ok(Stmt::Fail {
                    value,
                    span: self.span_from(token.span),
                })
            }
            TokenKind::Keyword(Keyword::Fn) => Err(self.error(
                tero_rules::functions::declaration::NESTED,
                token.span,
                "a `fn` declaration appears only at the top level of a file",
            )),
            TokenKind::Keyword(Keyword::Check) => Err(self.error(
                tero_rules::host::test::CHECK_PLACEMENT,
                token.span,
                "a `check` statement stands directly in a test body or a suite case body",
            )),
            _ => self.parse_expression_statement(),
        }
    }

    fn parse_expression_statement(&mut self) -> PResult<Stmt> {
        let expression = self.parse_expression()?;
        if self.at_punct(Punct::Eq) {
            let span = self.peek().span;
            if matches!(expression.kind, ExprKind::Field { .. }) {
                return Err(self.error(
                    tero_rules::types::value::IMMUTABLE,
                    span,
                    "a value can't change in place: there is no assignment to a field",
                ));
            }
            return Err(self.error(
                tero_rules::bindings::r#let::IMMUTABLE,
                span,
                "a binding can't change: there is no assignment",
            ));
        }
        self.expect_terminator(tero_rules::lexical::end::SEMICOLON, "the statement")?;
        Ok(Stmt::Expr(expression))
    }

    pub(crate) fn parse_let_statement(&mut self) -> PResult<LetStmt> {
        let start = self.bump();
        let pattern = self.parse_pattern()?;
        if self.at_punct(Punct::Colon) {
            let span = self.peek().span;
            return Err(self.error(
                tero_rules::bindings::r#let::NOTYPE,
                span,
                "a `let` has no type annotation: the type comes from the value",
            ));
        }
        self.expect_punct(
            Punct::Eq,
            tero_rules::bindings::r#let::FORM,
            "`=` and the value of the `let`",
        )?;
        let value = self.parse_body()?;
        self.expect_terminator(tero_rules::lexical::end::SEMICOLON, "the `let` statement")?;
        Ok(LetStmt {
            pattern,
            value,
            span: self.span_from(start.span),
        })
    }

    fn parse_with_statement(&mut self) -> PResult<Stmt> {
        let start = self.peek().span;
        let clause = self.parse_with_clause()?;
        if self.at_punct(Punct::LBrace) {
            let body = self.parse_block()?;
            let span = start.to(body.span);
            let expression = self.make_expr(ExprKind::With { clause, body }, span);
            self.expect_terminator(
                tero_rules::lexical::end::SEMICOLON,
                "the `with` block used as a statement",
            )?;
            return Ok(Stmt::Expr(expression));
        }
        self.expect_terminator(tero_rules::lexical::end::SEMICOLON, "the `with` statement")?;
        Ok(Stmt::With(clause))
    }

    pub(crate) fn parse_constant_value(&mut self) -> PResult<tero_ast::Expr> {
        match self.parse_body()? {
            Body::Expr(expression) => Ok(*expression),
            Body::Block(block) => Err(self.error(
                tero_rules::bindings::block::ONLY,
                block.span,
                "a constant is built from an expression: a block can't stand here",
            )),
        }
    }
}
