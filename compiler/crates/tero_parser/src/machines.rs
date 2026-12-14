use tero_ast::{
    AfterItem, Expr, ExprKind, Item, MachineDecl, OnItem, SignatureLines, StateDecl, StateItem,
    StateKind, Transition, TransitionTarget, TypeExpr, TypeExprKind, WorkItem,
};
use tero_base::Span;
use tero_lexer::{Keyword, Punct, TokenKind};

use crate::exprs::SpreadPolicy;
use crate::parser::{Flags, PResult, Parser, Trailing};

impl<'a> Parser<'a> {
    pub(crate) fn parse_machine_decl(
        &mut self,
        lines: SignatureLines,
        start: Span,
    ) -> PResult<Item> {
        if let Some(fails) = &lines.fails {
            let span = fails.first().map_or(start, |ty| ty.span);
            return Err(self.error(
                tero_rules::machines::decl::NO_FAILS,
                span,
                "a machine can't fail: it has no `fails` line",
            ));
        }
        self.bump();
        let name = self.expect_name("a machine name", tero_rules::machines::decl::FORM)?;
        if self.at_punct(Punct::Less) {
            let span = self.peek().span;
            return Err(self.error_undecided(
                tero_rules::machines::decl::GENERIC,
                span,
                &format!("type parameters on the machine `{}`", name.text),
            ));
        }
        self.expect_punct(
            Punct::LParen,
            tero_rules::machines::decl::FORM,
            "`(` and the parameters of the machine",
        )?;
        let params = self.parse_params(tero_rules::functions::parameter::FORM)?;
        self.expect_punct(
            Punct::Arrow,
            tero_rules::machines::decl::FORM,
            "`->` and the type `Machine<Context, Event, Rejection>`",
        )?;
        let machine_type = self.parse_type_plain()?;
        let (context, event, rejection) = self.split_machine_type(machine_type)?;
        let saved = std::mem::replace(&mut self.in_machine, true);
        let body = self.parse_machine_body();
        self.in_machine = saved;
        let (initial, states) = body?;
        Ok(Item::Machine(MachineDecl {
            needs: lines.needs,
            name,
            params,
            context,
            event,
            rejection,
            initial,
            states,
            span: self.span_from(start),
        }))
    }

    fn split_machine_type(&mut self, ty: TypeExpr) -> PResult<(TypeExpr, TypeExpr, TypeExpr)> {
        let span = ty.span;
        if let TypeExprKind::Named { name, args } = ty.kind
            && name.text == "Machine"
            && args.len() == 3
        {
            let mut args = args.into_iter();
            let context = args.next().expect("three arguments");
            let event = args.next().expect("three arguments");
            let rejection = args.next().expect("three arguments");
            return Ok((context, event, rejection));
        }
        Err(self.error(
            tero_rules::machines::decl::FORM,
            span,
            "the type of a machine is `Machine<Context, Event, Rejection>`",
        ))
    }

    fn parse_machine_body(&mut self) -> PResult<(Option<tero_ast::Block>, Vec<StateDecl>)> {
        self.expect_punct(
            Punct::LBrace,
            tero_rules::machines::decl::FORM,
            "`{` and the body of the machine",
        )?;
        let mut initial = None;
        if self.at_word("initial") && self.nth_is_punct(1, Punct::LBrace) {
            self.bump();
            initial = Some(self.parse_block()?);
        }
        let mut states = Vec::new();
        loop {
            if self.at_punct(Punct::RBrace) {
                break;
            }
            if self.at_eof() {
                return Err(
                    self.unexpected(tero_rules::machines::decl::FORM, "`}` to close the machine")
                );
            }
            let begin = self.pos;
            match self.parse_state() {
                Ok(state) => states.push(state),
                Err(_) => self.recover_unit(begin, true),
            }
        }
        self.bump();
        Ok((initial, states))
    }

    fn state_fields_ahead(&self) -> bool {
        self.at_punct(Punct::LBrace)
            && matches!(
                self.nth(1).kind,
                TokenKind::SnakeName(_) | TokenKind::PascalName(_)
            )
            && self.nth_is_punct(2, Punct::Colon)
    }

    fn parse_state(&mut self) -> PResult<StateDecl> {
        let start = self.peek().span;
        let leading = self.peek();
        let kind = if self.at_word("start") {
            self.bump();
            StateKind::Start
        } else if self.at_word("final") {
            self.bump();
            StateKind::Final
        } else if self.at_word("state") {
            StateKind::Plain
        } else {
            return Err(self.unexpected(
                tero_rules::machines::decl::FORM,
                "a state: `start state`, `state` or `final state`",
            ));
        };
        if !self.at_word("state") {
            return Err(self.unexpected(
                tero_rules::machines::decl::FORM,
                "`state` and the name of the state",
            ));
        }
        self.bump();
        let name = self.expect_name("a state name", tero_rules::machines::decl::FORM)?;
        if kind == StateKind::Final {
            if self.at_punct(Punct::LBrace) {
                let span = self.peek().span;
                return Err(self.error(
                    tero_rules::machines::state::FINAL,
                    span,
                    format!("the final state `{}` has no fields and no block", name.text),
                ));
            }
            self.expect_terminator(
                tero_rules::machines::state::FINAL,
                &format!("the final state `{}`", name.text),
            )?;
            return Ok(StateDecl {
                kind,
                name,
                fields: Vec::new(),
                items: Vec::new(),
                span: self.span_from(start),
            });
        }
        let mut fields = Vec::new();
        if self.state_fields_ahead() {
            self.bump();
            if kind == StateKind::Start {
                self.soft(
                    tero_rules::machines::state::START,
                    leading.span.to(name.span),
                    format!("the start state `{}` has no fields", name.text),
                );
            }
            fields = self.parse_field_decls()?;
            for field in &fields {
                self.check_binder(&field.name);
            }
        }
        let open = self.expect_punct(
            Punct::LBrace,
            tero_rules::machines::decl::FORM,
            "`{` and the items of the state",
        )?;
        let _ = open;
        let mut items = Vec::new();
        let mut latest = 0;
        let mut misplaced = false;
        loop {
            if self.at_punct(Punct::RBrace) {
                break;
            }
            if self.at_eof() {
                return Err(
                    self.unexpected(tero_rules::machines::decl::FORM, "`}` to close the state")
                );
            }
            let begin = self.pos;
            match self.parse_state_item() {
                Ok(item) => {
                    let (rank, span, name, belongs) = match &item {
                        StateItem::Work(work) => {
                            (0, work.span, "`work`", "before every `after` and `on` line")
                        }
                        StateItem::After(after) => (
                            1,
                            after.span,
                            "`after`",
                            "after the `work` items and before every `on` line",
                        ),
                        StateItem::On(on) => {
                            (2, on.span, "`on`", "after the `work` and `after` items")
                        }
                    };
                    if rank < latest && !misplaced {
                        misplaced = true;
                        self.soft(
                            tero_rules::machines::state::ITEM_ORDER,
                            span,
                            format!(
                                "the items of a state come in this order: `work`, then `after`, then `on`; this {name} item goes {belongs}"
                            ),
                        );
                    }
                    latest = latest.max(rank);
                    items.push(item);
                }
                Err(_) => {
                    let is_work =
                        self.token_at(begin).kind == TokenKind::SnakeName("work".to_string());
                    self.recover_unit(begin, is_work);
                }
            }
        }
        self.bump();
        Ok(StateDecl {
            kind,
            name,
            fields,
            items,
            span: self.span_from(start),
        })
    }

    fn parse_state_item(&mut self) -> PResult<StateItem> {
        let start = self.peek().span;
        if self.at_word("work") {
            self.bump();
            if !self.at_keyword(Keyword::Catch) {
                let span = self.peek().span;
                return Err(self.error(
                    tero_rules::machines::work::CATCH,
                    span,
                    "work always uses `catch`: write `work catch call { arms }`",
                ));
            }
            self.bump();
            if self.at_punct(Punct::Less) {
                let span = self.peek().span;
                return Err(self.error(
                    tero_rules::machines::work::CATCH_KINDS,
                    span,
                    "work always uses plain `catch`: `catch<...>` isn't allowed",
                ));
            }
            let call = self.parse_call_operand("work catch")?;
            self.expect_punct(
                Punct::LBrace,
                tero_rules::machines::work::ARMS,
                "`{` and the arms of the work",
            )?;
            let (arms, _) = self.parse_list(Punct::RBrace, Trailing::Allowed, |parser| {
                parser.parse_arm(true)
            })?;
            return Ok(StateItem::Work(WorkItem {
                call,
                arms,
                span: self.span_from(start),
            }));
        }
        if self.at_word("after") {
            self.bump();
            let duration = self.with_flags(
                Flags {
                    no_struct: false,
                    arrow_follows: true,
                },
                |parser| parser.parse_expression(),
            )?;
            self.expect_punct(
                Punct::FatArrow,
                tero_rules::machines::after::START,
                "`=>` and the outcome of the timer",
            )?;
            let outcome = self.parse_outcome(true)?;
            self.expect_terminator(tero_rules::machines::after::START, "the `after` line")?;
            return Ok(StateItem::After(AfterItem {
                duration,
                outcome,
                span: self.span_from(start),
            }));
        }
        if self.at_word("on") {
            self.bump();
            let pattern = self.parse_pattern()?;
            let guard = if self.eat_keyword(Keyword::When).is_some() {
                Some(self.with_flags(
                    Flags {
                        no_struct: false,
                        arrow_follows: true,
                    },
                    |parser| parser.parse_expression(),
                )?)
            } else {
                None
            };
            self.expect_punct(
                Punct::FatArrow,
                tero_rules::machines::on::FORM,
                "`=>` and the outcome of the `on` line",
            )?;
            let outcome = self.parse_outcome(true)?;
            self.expect_terminator(tero_rules::machines::on::FORM, "the `on` line")?;
            return Ok(StateItem::On(OnItem {
                pattern,
                guard,
                outcome,
                span: self.span_from(start),
            }));
        }
        Err(self.unexpected(tero_rules::machines::on::FORM, "`on`, `after` or `work`"))
    }

    pub(crate) fn parse_outcome(&mut self, strict: bool) -> PResult<Expr> {
        let token = self.peek();
        match &token.kind {
            TokenKind::SnakeName(text) if text == "reject" => {
                self.bump();
                let value = self.parse_expression()?;
                if self.at_word("set") {
                    let span = self.peek().span;
                    return Err(self.error(
                        tero_rules::machines::reject::NO_SET,
                        span,
                        "`reject` takes no `set`: the machine stays where it was",
                    ));
                }
                let span = self.span_from(token.span);
                Ok(self.make_expr(ExprKind::Reject(Box::new(value)), span))
            }
            TokenKind::Keyword(Keyword::Match) => {
                let matched = self.parse_match(true)?;
                let span = matched.span;
                Ok(self.make_expr(ExprKind::Match(matched), span))
            }
            TokenKind::Keyword(Keyword::Fail | Keyword::Try) => Err(self.error(
                tero_rules::machines::transition::NO_FAIL,
                token.span,
                "a machine can't fail: `try` and `fail` aren't allowed in a machine",
            )),
            _ if !strict && !self.at_word("stay") && !self.pascal_target_ahead() => {
                self.parse_expression()
            }
            _ => {
                let transition = self.parse_transition()?;
                let span = transition.span;
                Ok(self.make_expr(ExprKind::Transition(transition), span))
            }
        }
    }

    fn parse_transition(&mut self) -> PResult<Transition> {
        let token = self.peek();
        let target = if self.at_word("stay") {
            self.bump();
            TransitionTarget::Stay(token.span)
        } else if let TokenKind::PascalName(text) = &token.kind {
            self.bump();
            let name = self.name_from(token, text);
            let fields = if self.at_punct(Punct::LBrace) {
                self.bump();
                Some(self.parse_field_inits(SpreadPolicy::Free)?)
            } else {
                None
            };
            TransitionTarget::State { name, fields }
        } else {
            return Err(self.unexpected(
                tero_rules::machines::on::FORM,
                "a state name, `stay`, `reject` or `match`",
            ));
        };
        let set = if self.at_word("set") && self.nth_is_punct(1, Punct::LBrace) {
            self.bump();
            self.bump();
            Some(self.parse_field_inits(SpreadPolicy::Free)?)
        } else {
            None
        };
        Ok(Transition {
            target,
            set,
            span: self.span_from(token.span),
        })
    }

    fn pascal_target_ahead(&self) -> bool {
        matches!(self.peek().kind, TokenKind::PascalName(_))
            && !self.nth_is_punct(1, Punct::Dot)
            && !self.nth_is_punct(1, Punct::Less)
    }
}
