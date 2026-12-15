use tero_ast::{
    CheckArg, CheckStmt, Item, PatternKind, SignatureLines, SuiteCase, SuiteDecl, TestBody,
    TestDecl, TestStmt,
};
use tero_base::{Span, StringPart};
use tero_lexer::{Keyword, Punct, TokenKind};

use crate::parser::{PResult, Parser, Trailing};

impl<'a> Parser<'a> {
    pub(crate) fn parse_test_decl(&mut self, start: Span) -> PResult<Item> {
        let integration = self.eat_keyword(Keyword::Integration).is_some();
        self.expect_keyword(
            Keyword::Test,
            tero_rules::host::test::FORM,
            "`test` after `integration`",
        )?;
        let name_span = self.peek().span;
        let name = self.parse_case_name(
            tero_rules::host::test::FORM,
            "the name of the test as a string",
        )?;
        let body = self.parse_test_body()?;
        Ok(Item::Test(TestDecl {
            integration,
            name,
            name_span,
            body,
            span: self.span_from(start),
        }))
    }

    pub(crate) fn parse_suite_decl(&mut self, lines: SignatureLines, start: Span) -> PResult<Item> {
        if let Some(fails) = &lines.fails {
            let span = fails.first().map_or(start, |ty| ty.span);
            return Err(self.error(
                tero_rules::host::test::SUITE,
                span,
                "a suite has no `fails` line",
            ));
        }
        self.bump();
        let name = self.expect_name("a suite name", tero_rules::host::test::SUITE)?;
        let params = if self.at_punct(Punct::LParen) {
            self.bump();
            self.parse_params(tero_rules::functions::parameter::FORM)?
        } else {
            Vec::new()
        };
        self.expect_punct(
            Punct::LBrace,
            tero_rules::host::test::SUITE,
            "`{` and the cases of the suite",
        )?;
        let mut cases = Vec::new();
        loop {
            if self.at_punct(Punct::RBrace) {
                break;
            }
            if self.at_eof() {
                return Err(
                    self.unexpected(tero_rules::host::test::SUITE, "`}` to close the suite")
                );
            }
            let begin = self.pos;
            match self.parse_suite_case() {
                Ok(case) => cases.push(case),
                Err(_) => self.recover_unit(begin, true),
            }
        }
        self.bump();
        Ok(Item::Suite(SuiteDecl {
            needs: lines.needs,
            name,
            params,
            cases,
            span: self.span_from(start),
        }))
    }

    fn parse_suite_case(&mut self) -> PResult<SuiteCase> {
        let start = self.peek().span;
        let name = self.parse_case_name(
            tero_rules::host::test::SUITE,
            "the name of a suite case as a string",
        )?;
        let body = self.parse_test_body()?;
        Ok(SuiteCase {
            name,
            name_span: start,
            body,
            span: self.span_from(start),
        })
    }

    fn parse_case_name(&mut self, rule: tero_rules::RuleId, expected: &str) -> PResult<String> {
        let token = self.peek();
        let TokenKind::String(literal) = &token.kind else {
            return Err(self.unexpected(rule, expected));
        };
        self.bump();
        let mut name = String::new();
        for part in &literal.parts {
            match part {
                StringPart::Text(text) => name.push_str(text),
                StringPart::Interpolation { .. } => {
                    return Err(self.error(
                        tero_rules::host::test::FORM,
                        token.span,
                        "the name of a test has no interpolation",
                    ));
                }
            }
        }
        Ok(name)
    }

    fn parse_test_body(&mut self) -> PResult<TestBody> {
        let open = self.expect_punct(
            Punct::LBrace,
            tero_rules::host::test::FORM,
            "`{` and the body of the test",
        )?;
        let (statements, close) = self.parse_statement_list(|parser| {
            if parser.at_keyword(Keyword::Check) {
                Ok(TestStmt::Check(parser.parse_check_statement()?))
            } else {
                Ok(TestStmt::Stmt(parser.parse_statement()?))
            }
        })?;
        Ok(TestBody {
            statements,
            span: open.span.to(close.span),
        })
    }

    fn parse_check_statement(&mut self) -> PResult<CheckStmt> {
        let start = self.bump();
        let suite = self.expect_name("a suite name", tero_rules::host::test::CHECK_SUITE)?;
        let args = if self.at_punct(Punct::LParen) {
            self.bump();
            let (args, _) = self.parse_list(Punct::RParen, Trailing::Allowed, |parser| {
                parser.parse_check_argument()
            })?;
            args
        } else {
            Vec::new()
        };
        self.expect_terminator(tero_rules::lexical::end::SEMICOLON, "the `check` statement")?;
        Ok(CheckStmt {
            suite,
            args,
            span: self.span_from(start.span),
        })
    }

    fn parse_check_argument(&mut self) -> PResult<CheckArg> {
        if self.eat_keyword(Keyword::Any).is_none() {
            return Ok(CheckArg::Value(self.parse_expression()?));
        }
        let range_ahead = matches!(
            self.peek().kind,
            TokenKind::Int { .. }
                | TokenKind::Decimal(_)
                | TokenKind::Punct(Punct::Minus | Punct::DotDotEq)
        );
        if range_ahead {
            let pattern = self.parse_pattern()?;
            if !matches!(pattern.kind, PatternKind::Range { .. }) {
                return Err(self.error(
                    tero_rules::host::test::PROPERTY,
                    pattern.span,
                    "`any` takes a range pattern or a type",
                ));
            }
            return Ok(CheckArg::GeneratedRange { pattern });
        }
        Ok(CheckArg::GeneratedType(self.parse_type_plain()?))
    }
}
