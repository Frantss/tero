use tero_ast::{
    CapabilityRef, EffectDecl, HandlerBody, HandlerCall, HandlerDecl, HandlerGroupDecl, Item,
    LetStmt, OperationDecl, OperationImpl, Param, SignatureLines, WithClause,
};
use tero_base::{FileKind, Span};
use tero_lexer::{Keyword, Punct, TokenKind};

use crate::parser::{PResult, Parser, Trailing};

impl<'a> Parser<'a> {
    pub(crate) fn parse_capability_ref(
        &mut self,
        rule: tero_rules::RuleId,
    ) -> PResult<CapabilityRef> {
        let name = self.expect_name("a capability name", rule)?;
        let mut tag = None;
        if self.at_punct(Punct::Less) {
            let less = self.peek();
            if less.space_before {
                self.soft(
                    tero_rules::lexical::token::ANGLE,
                    less.span,
                    format!("the tag of `{}` follows the name with no space", name.text),
                );
            }
            self.bump();
            tag = Some(self.expect_name("a tag name", tero_rules::capabilities::tag::FORM)?);
            self.expect_punct(
                Punct::Greater,
                tero_rules::capabilities::tag::FORM,
                "`>` to close the tag",
            )?;
        }
        let span = self.span_from(name.span);
        Ok(CapabilityRef { name, tag, span })
    }

    pub(crate) fn parse_signature_lines(&mut self) -> PResult<SignatureLines> {
        let mut lines = SignatureLines::default();
        loop {
            if self.at_keyword(Keyword::Needs) {
                let keyword = self.bump();
                if lines.needs.is_some() || lines.fails.is_some() {
                    self.soft(
                        tero_rules::functions::lines::POSITION,
                        keyword.span,
                        "a `needs` line comes once, above the `fails` line",
                    );
                }
                let needs = self.parse_needs_list()?;
                self.check_line_order(
                    needs
                        .iter()
                        .map(|cap| {
                            let tag = cap
                                .tag
                                .as_ref()
                                .map_or(String::new(), |tag| tag.text.clone());
                            (format!("{}<{tag}>", cap.name.text), cap.span)
                        })
                        .collect(),
                );
                lines.needs = Some(needs);
                self.reject_line_terminator()?;
            } else if self.at_keyword(Keyword::Fails) {
                let keyword = self.bump();
                if lines.fails.is_some() {
                    self.soft(
                        tero_rules::functions::lines::POSITION,
                        keyword.span,
                        "a `fails` line comes once",
                    );
                }
                let fails = self.parse_fails_list()?;
                self.check_line_order(
                    fails
                        .iter()
                        .filter_map(|ty| match &ty.kind {
                            tero_ast::TypeExprKind::Named { name, .. } => {
                                Some((name.text.clone(), ty.span))
                            }
                            _ => None,
                        })
                        .collect(),
                );
                lines.fails = Some(fails);
                self.reject_line_terminator()?;
            } else {
                return Ok(lines);
            }
        }
    }

    /// The names of a `needs` or `fails` line come in alphabetical order, each once ([functions.lines.order_in_line]).
    fn check_line_order(&mut self, names: Vec<(String, tero_base::Span)>) {
        for pair in names.windows(2) {
            let ((before, _), (after, span)) = (&pair[0], &pair[1]);
            if before == after {
                self.soft(
                    tero_rules::functions::lines::ORDER_IN_LINE,
                    *span,
                    "a name comes once in a `needs` or `fails` line",
                );
            } else if before > after {
                self.soft(
                    tero_rules::functions::lines::ORDER_IN_LINE,
                    *span,
                    "the names of a `needs` or `fails` line come in alphabetical order",
                );
            }
        }
    }

    fn reject_line_terminator(&mut self) -> PResult<()> {
        if self.at_punct(Punct::Semicolon) {
            let span = self.peek().span;
            return Err(self.error(
                tero_rules::lexical::end::SIGNATURE_LINES,
                span,
                "a `needs` line and a `fails` line have no terminator",
            ));
        }
        Ok(())
    }

    pub(crate) fn parse_needs_list(&mut self) -> PResult<Vec<CapabilityRef>> {
        let mut capabilities = Vec::new();
        loop {
            capabilities
                .push(self.parse_capability_ref(tero_rules::functions::lines::ONLY_WHEN_NEEDED)?);
            if self.eat_punct(Punct::Comma).is_none() {
                return Ok(capabilities);
            }
        }
    }

    pub(crate) fn parse_fails_list(&mut self) -> PResult<Vec<tero_ast::TypeExpr>> {
        let mut types = Vec::new();
        loop {
            types.push(self.parse_type()?);
            if self.at_punct(Punct::Bar) {
                let bar = self.peek();
                self.soft(
                    tero_rules::failures::fails::NO_UNION,
                    bar.span,
                    "a `fails` line separates its types with `,`: a union isn't allowed",
                );
                while self.eat_punct(Punct::Bar).is_some() {
                    self.parse_type()?;
                }
            }
            if self.eat_punct(Punct::Comma).is_none() {
                return Ok(types);
            }
        }
    }

    pub(crate) fn parse_params(
        &mut self,
        missing_type_rule: tero_rules::RuleId,
    ) -> PResult<Vec<Param>> {
        let (params, _) = self.parse_list(Punct::RParen, Trailing::Allowed, |parser| {
            parser.parse_param(missing_type_rule)
        })?;
        Ok(params)
    }

    fn parse_param(&mut self, missing_type_rule: tero_rules::RuleId) -> PResult<Param> {
        let token = self.peek();
        let binder = match &token.kind {
            TokenKind::Underscore => {
                self.bump();
                tero_ast::Binder::Wildcard(token.span)
            }
            TokenKind::PascalName(_) if self.nth_is_punct(1, Punct::LBrace) => {
                return Err(self.error(
                    tero_rules::functions::parameter::NO_PATTERNS,
                    token.span,
                    "a parameter is a name, never a pattern: take the value apart with `let` in the body",
                ));
            }
            _ => {
                let name =
                    self.expect_name("a parameter name", tero_rules::functions::parameter::FORM)?;
                tero_ast::Binder::Name(name)
            }
        };
        if !self.at_punct(Punct::Colon) {
            let name_text = match &binder {
                tero_ast::Binder::Name(name) => name.text.clone(),
                tero_ast::Binder::Wildcard(_) => "_".to_string(),
            };
            let span = self.previous().span;
            return Err(self.error(
                missing_type_rule,
                span,
                format!("the parameter `{name_text}` has no type: write `{name_text}: Type`"),
            ));
        }
        self.bump();
        let ty = self.parse_type_plain()?;
        if self.at_punct(Punct::Eq) {
            let span = self.peek().span;
            return Err(self.error(
                tero_rules::functions::parameter::REQUIRED,
                span,
                "every parameter is required: there are no default parameters",
            ));
        }
        Ok(Param { binder, ty })
    }

    pub(crate) fn parse_with_clause(&mut self) -> PResult<WithClause> {
        let with_token = self.bump();
        let marked_try = if self.at_keyword(Keyword::Try) {
            self.bump();
            true
        } else if self.at_keyword(Keyword::Catch) {
            let span = self.peek().span;
            return Err(self.error(
                tero_rules::capabilities::with::FAILS_FORM,
                span,
                "`catch` can't apply to `with`",
            ));
        } else {
            false
        };
        let call = self.parse_handler_call()?;
        let for_capability = if self.eat_keyword(Keyword::For).is_some() {
            Some(self.parse_capability_ref(tero_rules::capabilities::tag::INSTALL)?)
        } else {
            None
        };
        let id = self.fresh();
        Ok(WithClause {
            id,
            marked_try,
            call,
            for_capability,
            span: self.span_from(with_token.span),
        })
    }

    fn parse_handler_call(&mut self) -> PResult<HandlerCall> {
        let token = self.peek();
        match &token.kind {
            TokenKind::PascalName(text) => {
                self.bump();
                let machine = self.name_from(token, text);
                self.expect_punct(
                    Punct::Dot,
                    tero_rules::capabilities::with::STATEMENT,
                    "`.run()` after the machine name",
                )?;
                if !self.at_word("run") {
                    return Err(self.unexpected(
                        tero_rules::capabilities::with::STATEMENT,
                        "`run` after the machine name",
                    ));
                }
                self.bump();
                self.expect_punct(
                    Punct::LParen,
                    tero_rules::capabilities::with::STATEMENT,
                    "`(`",
                )?;
                self.expect_punct(
                    Punct::RParen,
                    tero_rules::capabilities::with::STATEMENT,
                    "`)`",
                )?;
                Ok(HandlerCall::MachineRun { machine })
            }
            TokenKind::SnakeName(text) => {
                self.bump();
                let name = self.name_from(token, text);
                self.expect_punct(
                    Punct::LParen,
                    tero_rules::capabilities::with::STATEMENT,
                    "`(` and the arguments of the handler",
                )?;
                let (args, _) = self.parse_list(Punct::RParen, Trailing::Allowed, |parser| {
                    parser.parse_expression()
                })?;
                Ok(HandlerCall::Handler { name, args })
            }
            _ => Err(self.unexpected(
                tero_rules::capabilities::with::STATEMENT,
                "a handler call after `with`",
            )),
        }
    }

    pub(crate) fn parse_effect_decl(
        &mut self,
        lines: SignatureLines,
        start: Span,
    ) -> PResult<Item> {
        if lines.needs.is_some() || lines.fails.is_some() {
            return Err(self.error(
                if lines.needs.is_some() {
                    tero_rules::capabilities::effect::ONLY_FAILURES
                } else {
                    tero_rules::capabilities::effect::FORM
                },
                start,
                "an effect declaration has no `needs` or `fails` line of its own: only its operations list failures",
            ));
        }
        self.bump();
        let name = self.expect_name("a capability name", tero_rules::capabilities::effect::FORM)?;
        if self.at_punct(Punct::Less) {
            let span = self.peek().span;
            return Err(self.error(
                tero_rules::capabilities::effect::GENERIC,
                span,
                format!(
                    "the effect `{}` takes no type parameters: its operations may be generic",
                    name.text
                ),
            ));
        }
        self.expect_punct(
            Punct::LBrace,
            tero_rules::capabilities::effect::FORM,
            "`{` and the operations of the effect",
        )?;
        let mut operations = Vec::new();
        loop {
            if self.at_punct(Punct::RBrace) {
                break;
            }
            if self.at_eof() {
                return Err(self.unexpected(
                    tero_rules::capabilities::effect::FORM,
                    "`}` to close the effect",
                ));
            }
            let begin = self.pos;
            match self.parse_operation_decl() {
                Ok(operation) => operations.push(operation),
                Err(_) => self.recover_unit(begin, false),
            }
        }
        self.bump();
        Ok(Item::Effect(EffectDecl {
            name,
            operations,
            span: self.span_from(start),
        }))
    }

    fn parse_operation_decl(&mut self) -> PResult<OperationDecl> {
        let start = self.peek().span;
        if self.at_keyword(Keyword::Needs) {
            return Err(self.error(
                tero_rules::capabilities::effect::ONLY_FAILURES,
                start,
                "an operation has no `needs` line: the capabilities an implementation uses belong to its handler",
            ));
        }
        let fails = if self.eat_keyword(Keyword::Fails).is_some() {
            Some(self.parse_fails_list()?)
        } else {
            None
        };
        let name = self.expect_field_name(
            "an operation name",
            tero_rules::capabilities::effect::OPERATION,
        )?;
        let type_params = if self.at_punct(Punct::Less) {
            self.parse_type_params()?
        } else {
            Vec::new()
        };
        self.expect_punct(
            Punct::LParen,
            tero_rules::capabilities::effect::SIGNATURE,
            "`(` and the parameters of the operation",
        )?;
        let params = self.parse_params(tero_rules::capabilities::effect::SIGNATURE)?;
        self.expect_punct(
            Punct::Arrow,
            tero_rules::capabilities::effect::SIGNATURE,
            "`->` and the return type of the operation",
        )?;
        let result = self.parse_type_plain()?;
        self.expect_terminator(
            tero_rules::capabilities::effect::OPERATION,
            &format!("the operation `{}`", name.text),
        )?;
        Ok(OperationDecl {
            fails,
            name,
            type_params,
            params,
            result,
            span: self.span_from(start),
        })
    }

    pub(crate) fn parse_handler_decl(
        &mut self,
        lines: SignatureLines,
        start: Span,
    ) -> PResult<Item> {
        self.bump();
        let name = self.expect_name("a handler name", tero_rules::capabilities::handler::FORM)?;
        self.expect_punct(
            Punct::LParen,
            tero_rules::capabilities::handler::FORM,
            "`(` and the parameters of the handler",
        )?;
        let params = self.parse_params(tero_rules::functions::parameter::FORM)?;
        if self.eat_punct(Punct::Arrow).is_some() {
            let capability = self.expect_name(
                "the capability the handler implements",
                tero_rules::capabilities::handler::FORM,
            )?;
            let body =
                if self.kind == FileKind::Library && self.eat_punct(Punct::Semicolon).is_some() {
                    None
                } else {
                    Some(self.parse_handler_body()?)
                };
            return Ok(Item::Handler(HandlerDecl {
                lines,
                name,
                params,
                capability,
                body,
                span: self.span_from(start),
            }));
        }
        if self.at_punct(Punct::LBrace) {
            return self.parse_handler_group(lines, name, params, start);
        }
        Err(self.unexpected(
            tero_rules::capabilities::handler::FORM,
            "`->` and the capability the handler implements, or `{` for a handler group",
        ))
    }

    fn parse_handler_group(
        &mut self,
        lines: SignatureLines,
        name: tero_ast::Name,
        params: Vec<Param>,
        start: Span,
    ) -> PResult<Item> {
        let open = self.bump();
        let diagnostics_before = self.diagnostics.len();
        let (installs, _) = self.parse_statement_list(|parser| {
            if !parser.at_keyword(Keyword::With) {
                return Err(parser.unexpected(
                    tero_rules::capabilities::group::FORM,
                    "a `with` statement: a handler group holds only `with` statements",
                ));
            }
            let clause = parser.parse_with_clause()?;
            if parser.at_punct(Punct::LBrace) {
                let span = parser.peek().span;
                return Err(parser.error(
                    tero_rules::capabilities::group::FORM,
                    span,
                    "a handler group holds `with` statements, not `with` blocks",
                ));
            }
            parser
                .expect_terminator(tero_rules::lexical::end::SEMICOLON, "the `with` statement")?;
            Ok(clause)
        })?;
        if installs.is_empty() && self.diagnostics.len() == diagnostics_before {
            self.soft(
                tero_rules::capabilities::group::NOT_EMPTY,
                open.span.to(self.previous().span),
                format!("the handler group `{}` has no `with` line", name.text),
            );
        }
        Ok(Item::HandlerGroup(HandlerGroupDecl {
            lines,
            name,
            params,
            installs,
            span: self.span_from(start),
        }))
    }

    fn parse_handler_body(&mut self) -> PResult<HandlerBody> {
        let open = self.expect_punct(
            Punct::LBrace,
            tero_rules::capabilities::handler::FORM,
            "`{` and the body of the handler",
        )?;
        let mut setup: Vec<LetStmt> = Vec::new();
        let mut operations: Vec<OperationImpl> = Vec::new();
        let mut cleanup = None;
        loop {
            if self.at_punct(Punct::RBrace) {
                break;
            }
            if self.at_eof() {
                return Err(self.unexpected(
                    tero_rules::capabilities::handler::FORM,
                    "`}` to close the handler",
                ));
            }
            let begin = self.pos;
            let step = self.parse_handler_member(&mut setup, &mut operations, &mut cleanup);
            if step.is_err() {
                let is_let = self.token_at(begin).kind == TokenKind::Keyword(Keyword::Let);
                self.recover_unit(begin, !is_let);
            }
        }
        let close = self.bump();
        let _ = open;
        let _ = close;
        Ok(HandlerBody {
            setup,
            operations,
            cleanup,
        })
    }

    fn parse_handler_member(
        &mut self,
        setup: &mut Vec<LetStmt>,
        operations: &mut Vec<OperationImpl>,
        cleanup: &mut Option<tero_ast::Block>,
    ) -> PResult<()> {
        let token = self.peek();
        match &token.kind {
            TokenKind::Keyword(Keyword::Let) => {
                if !operations.is_empty() || cleanup.is_some() {
                    self.soft(
                        tero_rules::capabilities::handler::BODY_ORDER,
                        token.span,
                        "a handler body has its setup `let` statements first, then the operations, then `cleanup`",
                    );
                }
                setup.push(self.parse_let_statement()?);
                Ok(())
            }
            TokenKind::Keyword(Keyword::Cleanup) => {
                self.bump();
                if cleanup.is_some() {
                    self.soft(
                        tero_rules::capabilities::handler::BODY_ORDER,
                        token.span,
                        "a handler has one `cleanup` block",
                    );
                }
                *cleanup = Some(self.parse_block()?);
                Ok(())
            }
            TokenKind::SnakeName(_) if self.nth_is_punct(1, Punct::LParen) => {
                if cleanup.is_some() {
                    self.soft(
                        tero_rules::capabilities::handler::BODY_ORDER,
                        token.span,
                        "a handler body has its operations before `cleanup`",
                    );
                }
                operations.push(self.parse_operation_impl()?);
                Ok(())
            }
            TokenKind::Keyword(_) => Err(self.error(
                tero_rules::capabilities::handler::SETUP_STATEMENTS,
                token.span,
                "the setup of a handler holds only `let` statements",
            )),
            _ => Err(self.unexpected(
                tero_rules::capabilities::handler::FORM,
                "a `let` statement, an operation or `cleanup`",
            )),
        }
    }

    fn parse_operation_impl(&mut self) -> PResult<OperationImpl> {
        let start = self.peek().span;
        let name =
            self.expect_name("an operation name", tero_rules::capabilities::handler::FORM)?;
        self.expect_punct(
            Punct::LParen,
            tero_rules::capabilities::handler::FORM,
            "`(` and the parameters of the operation",
        )?;
        let (params, _) = self.parse_list(Punct::RParen, Trailing::Allowed, |parser| {
            let binder = parser.parse_value_parameter()?;
            if parser.at_punct(Punct::Colon) {
                let span = parser.peek().span;
                return Err(parser.error(
                    tero_rules::capabilities::handler::OPERATION_TYPES,
                    span,
                    "an operation is written without types: it takes them from the effect declaration",
                ));
            }
            Ok(binder)
        })?;
        if self.at_punct(Punct::Arrow) {
            let span = self.peek().span;
            return Err(self.error(
                tero_rules::capabilities::handler::OPERATION_TYPES,
                span,
                "an operation is written without a return type: it takes it from the effect declaration",
            ));
        }
        let body = self.parse_block()?;
        Ok(OperationImpl {
            name,
            params,
            body,
            span: self.span_from(start),
        })
    }
}
