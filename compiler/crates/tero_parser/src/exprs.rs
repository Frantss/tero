use tero_ast::{
    Arm, ArrayItem, BinaryOp, Binder, Block, Body, Call, Expr, ExprKind, FieldInit, Literal,
    MapEntry, MatchExpr, Name, Namespace, UnaryOp,
};
use tero_base::Span;
use tero_lexer::{Keyword, Punct, TokenKind};

use crate::parser::{
    Abort, Flags, PResult, Parser, Trailing, describe, is_contextual_word, keyword_rule,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpreadPolicy {
    Record,
    Variant,
    Free,
}

impl<'a> Parser<'a> {
    pub(crate) fn make_expr(&mut self, kind: ExprKind, span: Span) -> Expr {
        Expr {
            id: self.fresh(),
            kind,
            span,
        }
    }

    pub(crate) fn parse_expression(&mut self) -> PResult<Expr> {
        let (head, reach) = self.measured(|parser| parser.parse_logic())?;
        if self.at_punct(Punct::PipeArrow) {
            self.parse_pipe(head, reach)
        } else {
            Ok(head)
        }
    }

    fn binary(&mut self, op: BinaryOp, op_span: Span, left: Expr, right: Expr) -> Expr {
        let span = left.span.to(right.span);
        self.make_expr(
            ExprKind::Binary {
                op,
                op_span,
                left: Box::new(left),
                right: Box::new(right),
            },
            span,
        )
    }

    fn parse_logic(&mut self) -> PResult<Expr> {
        let (mut left, reach) = self.measured(|parser| parser.parse_comparison())?;
        let mut chain = self.begin_chain(reach);
        let mut first: Option<BinaryOp> = None;
        let mut mixed = false;
        loop {
            let op = match self.peek().kind {
                TokenKind::Keyword(Keyword::And) => BinaryOp::And,
                TokenKind::Keyword(Keyword::Or) => BinaryOp::Or,
                _ => break,
            };
            let token = self.bump();
            if first.is_some_and(|earlier| earlier != op) && !mixed {
                mixed = true;
                self.soft(
                    tero_rules::expressions::logic::NO_MIXING,
                    token.span,
                    "`and` and `or` are mixed without parentheses: group one of them",
                );
            }
            first.get_or_insert(op);
            let (right, reach) = self.measured(|parser| parser.parse_comparison())?;
            self.extend_chain(&mut chain, reach)?;
            left = self.binary(op, token.span, left, right);
        }
        Ok(left)
    }

    fn comparison_operator(&self) -> Option<BinaryOp> {
        match self.peek().kind {
            TokenKind::Punct(Punct::EqEq) => Some(BinaryOp::Equal),
            TokenKind::Punct(Punct::NotEq) => Some(BinaryOp::NotEqual),
            TokenKind::Punct(Punct::Less) => Some(BinaryOp::Less),
            TokenKind::Punct(Punct::LessEq) => Some(BinaryOp::LessEqual),
            TokenKind::Punct(Punct::Greater) => Some(BinaryOp::Greater),
            TokenKind::Punct(Punct::GreaterEq) => Some(BinaryOp::GreaterEqual),
            _ => None,
        }
    }

    fn parse_comparison(&mut self) -> PResult<Expr> {
        let (mut left, reach) = self.measured(|parser| parser.parse_additive())?;
        let mut chain = self.begin_chain(reach);
        let mut compared = false;
        while let Some(op) = self.comparison_operator() {
            let token = self.bump();
            let ordering = !matches!(op, BinaryOp::Equal | BinaryOp::NotEqual);
            if ordering && (!token.space_before || !self.peek().space_before) {
                self.soft(
                    tero_rules::lexical::token::ANGLE,
                    token.span,
                    "a comparison operator needs whitespace before and after it",
                );
            }
            if compared {
                self.soft(
                    tero_rules::expressions::precedence::CHAINED_COMPARISON,
                    token.span,
                    "comparison operators can't be chained: put parentheses around one comparison",
                );
            }
            compared = true;
            let (right, reach) = self.measured(|parser| parser.parse_additive())?;
            self.extend_chain(&mut chain, reach)?;
            left = self.binary(op, token.span, left, right);
        }
        Ok(left)
    }

    fn parse_additive(&mut self) -> PResult<Expr> {
        let (mut left, reach) = self.measured(|parser| parser.parse_multiplicative())?;
        let mut chain = self.begin_chain(reach);
        loop {
            let op = match self.peek().kind {
                TokenKind::Punct(Punct::Plus) => BinaryOp::Add,
                TokenKind::Punct(Punct::Minus) => BinaryOp::Subtract,
                _ => break,
            };
            let token = self.bump();
            let (right, reach) = self.measured(|parser| parser.parse_multiplicative())?;
            self.extend_chain(&mut chain, reach)?;
            left = self.binary(op, token.span, left, right);
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> PResult<Expr> {
        let (mut left, reach) = self.measured(|parser| parser.parse_unary())?;
        let mut chain = self.begin_chain(reach);
        loop {
            let op = match self.peek().kind {
                TokenKind::Punct(Punct::Star) => BinaryOp::Multiply,
                TokenKind::Punct(Punct::Slash) => BinaryOp::Divide,
                TokenKind::Punct(Punct::Percent) => {
                    let span = self.peek().span;
                    return Err(self.error(
                        tero_rules::expressions::arithmetic::NO_REMAINDER,
                        span,
                        "there is no remainder operator: `%` means only the pipe placeholder; call `Int.remainder`",
                    ));
                }
                _ => break,
            };
            let token = self.bump();
            let (right, reach) = self.measured(|parser| parser.parse_unary())?;
            self.extend_chain(&mut chain, reach)?;
            left = self.binary(op, token.span, left, right);
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> PResult<Expr> {
        let op = match self.peek().kind {
            TokenKind::Punct(Punct::Minus) => UnaryOp::Negate,
            TokenKind::Keyword(Keyword::Not) => UnaryOp::Not,
            _ => return self.parse_postfix(),
        };
        let token = self.bump();
        let operand = self.nested(|parser| parser.parse_unary())?;
        let span = token.span.to(operand.span);
        Ok(self.make_expr(
            ExprKind::Unary {
                op,
                operand: Box::new(operand),
            },
            span,
        ))
    }

    fn parse_postfix(&mut self) -> PResult<Expr> {
        let (mut base, reach) = self.measured(|parser| parser.parse_primary())?;
        let mut chain = self.begin_chain(reach);
        loop {
            if self.at_punct(Punct::Dot) {
                base = self.parse_field_access(base)?;
                self.extend_chain(&mut chain, 0)?;
            } else if self.at_punct(Punct::LBracket) {
                let bracket = self.peek();
                return Err(self.error(
                    tero_rules::expressions::form::NO_INDEX,
                    bracket.span,
                    "there is no index expression: read an array item with `Array.get`",
                ));
            } else {
                return Ok(base);
            }
        }
    }

    fn parse_field_access(&mut self, base: Expr) -> PResult<Expr> {
        let dot = self.bump();
        let token = self.peek();
        let text = match &token.kind {
            TokenKind::SnakeName(text) => text.clone(),
            TokenKind::Keyword(keyword) => {
                return Err(self.error_undecided(
                    tero_rules::names::keyword::AFTER_DOT,
                    token.span,
                    &format!("the keyword `{}` after `.`", keyword.text()),
                ));
            }
            _ => {
                return Err(
                    self.unexpected(tero_rules::notation::GRAMMAR, "a field name after `.`")
                );
            }
        };
        self.bump();
        if self.at_punct(Punct::LParen) {
            return Err(self.error(
                tero_rules::expressions::call::NO_DOT_CALL,
                dot.span.to(token.span),
                format!("`.{text}(...)` is a call on a value: a `.` after a value is always field access"),
            ));
        }
        self.check_field_word(&text, token.span);
        let field = self.name_from(token, &text);
        let span = base.span.to(token.span);
        Ok(self.make_expr(
            ExprKind::Field {
                base: Box::new(base),
                field,
            },
            span,
        ))
    }

    pub(crate) fn check_field_word(&mut self, text: &str, span: Span) {
        if self.in_machine && is_contextual_word(text) {
            self.soft_undecided(
                tero_rules::names::keyword::CONTEXTUAL_FIELD,
                span,
                &format!("the machine word `{text}` after `.` inside a machine"),
            );
        }
    }

    fn parse_primary(&mut self) -> PResult<Expr> {
        self.nested(|parser| parser.parse_primary_form())
    }

    fn parse_primary_form(&mut self) -> PResult<Expr> {
        let token = self.peek();
        match &token.kind {
            TokenKind::Int { magnitude } => {
                self.bump();
                if *magnitude > i64::MAX as u64 {
                    self.soft(
                        tero_rules::lexical::number::RANGE,
                        token.span,
                        "this Int literal is outside the 64-bit signed range",
                    );
                }
                let literal = Literal::Int {
                    magnitude: *magnitude,
                };
                Ok(self.make_expr(ExprKind::Literal(literal), token.span))
            }
            TokenKind::Float { value } => {
                self.bump();
                Ok(self.make_expr(ExprKind::Literal(Literal::Float(*value)), token.span))
            }
            TokenKind::Decimal(decimal) => {
                self.bump();
                Ok(self.make_expr(ExprKind::Literal(Literal::Decimal(*decimal)), token.span))
            }
            TokenKind::String(literal) => {
                self.bump();
                let text = self.text_from(literal, token.span);
                Ok(self.make_expr(ExprKind::Literal(Literal::String(text)), token.span))
            }
            TokenKind::Time(value) => {
                self.bump();
                Ok(self.make_expr(ExprKind::Literal(Literal::Time(value.clone())), token.span))
            }
            TokenKind::Keyword(Keyword::True) => {
                self.bump();
                Ok(self.make_expr(ExprKind::Literal(Literal::Bool(true)), token.span))
            }
            TokenKind::Keyword(Keyword::False) => {
                self.bump();
                Ok(self.make_expr(ExprKind::Literal(Literal::Bool(false)), token.span))
            }
            TokenKind::Punct(Punct::LParen) => self.parse_parenthesised(),
            TokenKind::Punct(Punct::LBracket) => self.parse_array(),
            TokenKind::Punct(Punct::HashBrace) => self.parse_map(),
            TokenKind::Punct(Punct::HashBracket) => self.parse_set(),
            TokenKind::Punct(Punct::Percent) => self.parse_placeholder(),
            TokenKind::Punct(Punct::LBrace) => Err(self.error(
                tero_rules::bindings::block::ONLY,
                token.span,
                "a block can't stand here: a block appears only as a let value, a match arm value, a function value body, and the body of `catch` and `with`",
            )),
            TokenKind::Keyword(Keyword::Match) => {
                let matched = self.parse_match(false)?;
                let span = matched.span;
                Ok(self.make_expr(ExprKind::Match(matched), span))
            }
            TokenKind::Keyword(Keyword::Try) => self.parse_try(),
            TokenKind::Keyword(Keyword::Catch) => self.parse_catch(),
            TokenKind::Keyword(Keyword::Fail) => self.parse_fail(),
            TokenKind::Keyword(Keyword::With) => self.parse_with_expression(),
            TokenKind::SnakeName(_) => self.parse_snake_operand(),
            TokenKind::PascalName(_) => self.parse_pascal_operand(),
            TokenKind::Underscore => Err(self.error(
                tero_rules::lexical::name::WILDCARD,
                token.span,
                "`_` is not a name: it can't be read",
            )),
            TokenKind::Keyword(keyword) => Err(self.error(
                keyword_rule(*keyword),
                token.span,
                format!("the keyword `{}` can't be used as a name", keyword.text()),
            )),
            _ => Err(self.unexpected(tero_rules::notation::GRAMMAR, "an expression")),
        }
    }

    fn parse_placeholder(&mut self) -> PResult<Expr> {
        let token = self.bump();
        if self.in_step {
            self.placeholders += 1;
        } else {
            self.soft(
                tero_rules::expressions::pipe::PLACEHOLDER_OUTSIDE,
                token.span,
                "`%` stands only in a pipe step",
            );
        }
        Ok(self.make_expr(ExprKind::Placeholder, token.span))
    }

    fn function_value_ahead(&self) -> bool {
        if self.flags.arrow_follows {
            return false;
        }
        let mut index = 1;
        loop {
            match self.nth(index).kind {
                TokenKind::Punct(Punct::RParen) => {
                    return self.nth_is_punct(index + 1, Punct::FatArrow);
                }
                TokenKind::SnakeName(_) | TokenKind::Underscore => {
                    index += 1;
                    match self.nth(index).kind {
                        TokenKind::Punct(Punct::Comma) => index += 1,
                        TokenKind::Punct(Punct::RParen) => {}
                        _ => return false,
                    }
                }
                _ => return false,
            }
        }
    }

    fn annotated_parameter_ahead(&self) -> bool {
        matches!(
            self.nth(1).kind,
            TokenKind::SnakeName(_) | TokenKind::Underscore
        ) && self.nth_is_punct(2, Punct::Colon)
    }

    fn parse_parenthesised(&mut self) -> PResult<Expr> {
        let open = self.peek();
        if self.function_value_ahead() {
            return self.parse_function_value();
        }
        if !self.flags.arrow_follows && self.annotated_parameter_ahead() {
            return Err(self.error(
                tero_rules::expressions::function::INFERRED,
                open.span.to(self.nth(2).span),
                "a function value has no type annotations: its types are inferred",
            ));
        }
        self.bump();
        if let Some(close) = self.eat_punct(Punct::RParen) {
            let span = open.span.to(close.span);
            return Ok(self.make_expr(ExprKind::Literal(Literal::Unit), span));
        }
        let inner = self.with_flags(Flags::default(), |parser| parser.parse_expression())?;
        let close = self.expect_punct(
            Punct::RParen,
            tero_rules::notation::GRAMMAR,
            "`)` to close the parenthesised expression",
        )?;
        let span = open.span.to(close.span);
        Ok(self.make_expr(ExprKind::Paren(Box::new(inner)), span))
    }

    fn parse_function_value(&mut self) -> PResult<Expr> {
        let open = self.bump();
        let (params, _) = self.parse_list(Punct::RParen, Trailing::Allowed, |parser| {
            parser.parse_value_parameter()
        })?;
        self.finish_function_value(open.span, params)
    }

    pub(crate) fn parse_value_parameter(&mut self) -> PResult<Binder> {
        let token = self.peek();
        match &token.kind {
            TokenKind::Underscore => {
                self.bump();
                Ok(Binder::Wildcard(token.span))
            }
            _ => {
                let name =
                    self.expect_name("a parameter name", tero_rules::expressions::function::FORM)?;
                self.check_binder(&name);
                Ok(Binder::Name(name))
            }
        }
    }

    fn finish_function_value(&mut self, start: Span, params: Vec<Binder>) -> PResult<Expr> {
        self.expect_punct(
            Punct::FatArrow,
            tero_rules::expressions::function::FORM,
            "`=>` after the parameters of a function value",
        )?;
        let body = self.with_flags(Flags::default(), |parser| parser.parse_body())?;
        let span = self.span_from(start);
        Ok(self.make_expr(ExprKind::Function { params, body }, span))
    }

    pub(crate) fn parse_body(&mut self) -> PResult<Body> {
        if self.at_punct(Punct::LBrace) {
            Ok(Body::Block(self.parse_block()?))
        } else {
            Ok(Body::Expr(Box::new(self.parse_expression()?)))
        }
    }

    fn parse_snake_operand(&mut self) -> PResult<Expr> {
        let token = self.bump();
        let text = match &token.kind {
            TokenKind::SnakeName(text) => text.clone(),
            _ => unreachable!("a snake operand starts with a snake name"),
        };
        let name = self.name_from(token, &text);
        if self.at_punct(Punct::FatArrow) && !self.flags.arrow_follows {
            self.soft(
                tero_rules::expressions::function::FORM,
                token.span,
                format!("the parameters of a function value are always in parentheses: write `({text}) => ...`"),
            );
            self.check_binder(&name);
            return self.finish_function_value(token.span, vec![Binder::Name(name)]);
        }
        let type_args = self.parse_call_type_args()?;
        if self.at_punct(Punct::LParen) {
            return self.parse_call_arguments(token.span, None, name, type_args);
        }
        Ok(self.make_expr(ExprKind::Name(name), token.span))
    }

    fn parse_call_type_args(&mut self) -> PResult<Vec<tero_ast::TypeExpr>> {
        if !(self.at_punct(Punct::Less) && !self.peek().space_before) {
            return Ok(Vec::new());
        }
        let args = self.speculate(|parser| {
            let args = parser.parse_type_args()?;
            if parser.at_punct(Punct::LParen) {
                Ok(args)
            } else {
                Err(Abort)
            }
        })?;
        Ok(args.unwrap_or_default())
    }

    fn parse_call_arguments(
        &mut self,
        start: Span,
        namespace: Option<Namespace>,
        name: Name,
        type_args: Vec<tero_ast::TypeExpr>,
    ) -> PResult<Expr> {
        self.bump();
        let (args, _) = self.parse_list(Punct::RParen, Trailing::Allowed, |parser| {
            parser.parse_expression()
        })?;
        let span = self.span_from(start);
        Ok(self.make_expr(
            ExprKind::Call(Call {
                namespace,
                name,
                type_args,
                args,
            }),
            span,
        ))
    }

    fn brace_holds_arms(&self) -> bool {
        let mut depth: usize = 0;
        let mut index = 0;
        loop {
            match self.nth(index).kind {
                TokenKind::Eof => return false,
                TokenKind::Punct(
                    Punct::LParen
                    | Punct::LBracket
                    | Punct::LBrace
                    | Punct::HashBrace
                    | Punct::HashBracket,
                ) => depth += 1,
                TokenKind::Punct(Punct::RParen | Punct::RBracket | Punct::RBrace) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return false;
                    }
                }
                TokenKind::Punct(Punct::FatArrow) if depth == 1 => return true,
                _ => {}
            }
            index += 1;
        }
    }

    fn braces_start_value(&mut self) -> bool {
        if !self.at_punct(Punct::LBrace) {
            return false;
        }
        if !self.flags.no_struct {
            return true;
        }
        if self.brace_holds_arms() {
            return false;
        }
        let span = self.peek().span;
        self.soft_undecided(
            tero_rules::matching::r#match::SCRUTINEE_LITERAL,
            span,
            "a record or variant value with braces as the matched value",
        );
        true
    }

    fn parse_pascal_operand(&mut self) -> PResult<Expr> {
        let token = self.bump();
        let text = match &token.kind {
            TokenKind::PascalName(text) => text.clone(),
            _ => unreachable!("a pascal operand starts with a pascal name"),
        };
        let name = self.name_from(token, &text);
        let mut namespace_args = Vec::new();
        if self.at_punct(Punct::Less) && !self.peek().space_before {
            let args = self.speculate(|parser| {
                let args = parser.parse_type_args()?;
                if parser.at_punct(Punct::Dot) || parser.at_punct(Punct::LBrace) {
                    Ok(args)
                } else {
                    Err(Abort)
                }
            })?;
            namespace_args = args.unwrap_or_default();
        }
        if self.at_punct(Punct::Dot) {
            return self.parse_qualified(token.span, name, namespace_args);
        }
        if self.braces_start_value() {
            self.bump();
            let fields = self.parse_field_inits(SpreadPolicy::Record)?;
            let span = self.span_from(token.span);
            return Ok(self.make_expr(
                ExprKind::Record {
                    type_name: name,
                    type_args: namespace_args,
                    fields,
                },
                span,
            ));
        }
        Ok(self.make_expr(ExprKind::Name(name), token.span))
    }

    fn parse_qualified(
        &mut self,
        start: Span,
        owner: Name,
        owner_args: Vec<tero_ast::TypeExpr>,
    ) -> PResult<Expr> {
        let dot = self.bump();
        let token = self.peek();
        match &token.kind {
            TokenKind::SnakeName(text) => {
                self.bump();
                self.check_field_word(text, token.span);
                let member = self.name_from(token, text);
                let call_args = self.parse_call_type_args()?;
                if self.at_punct(Punct::LParen) {
                    let namespace = Namespace {
                        name: owner,
                        type_args: owner_args,
                    };
                    return self.parse_call_arguments(start, Some(namespace), member, call_args);
                }
                if !owner_args.is_empty() {
                    return Err(self.error(
                        tero_rules::notation::GRAMMAR,
                        token.span,
                        format!("`{}<...>.{text}` is not a call: type arguments on a qualifier are followed by a call", owner.text),
                    ));
                }
                let base = self.make_expr(ExprKind::Name(owner), start);
                let span = start.to(token.span);
                Ok(self.make_expr(
                    ExprKind::Field {
                        base: Box::new(base),
                        field: member,
                    },
                    span,
                ))
            }
            TokenKind::Keyword(keyword) if self.nth_is_punct(1, Punct::LParen) => {
                self.bump();
                let member = self.name_from(token, keyword.text());
                let namespace = Namespace {
                    name: owner,
                    type_args: owner_args,
                };
                self.parse_call_arguments(start, Some(namespace), member, Vec::new())
            }
            TokenKind::Keyword(keyword) => Err(self.error_undecided(
                tero_rules::names::keyword::AFTER_DOT,
                token.span,
                &format!("the keyword `{}` after `.`", keyword.text()),
            )),
            TokenKind::PascalName(text) => {
                self.bump();
                let variant = self.name_from(token, text);
                let mut type_args = owner_args;
                if self.at_punct(Punct::Less)
                    && !self.peek().space_before
                    && let Some(args) = self.speculate(|parser| parser.parse_type_args())?
                {
                    type_args = args;
                }
                let fields = if self.braces_start_value() {
                    self.bump();
                    Some(self.parse_field_inits(SpreadPolicy::Variant)?)
                } else {
                    None
                };
                let span = self.span_from(start);
                Ok(self.make_expr(
                    ExprKind::Variant {
                        type_name: owner,
                        type_args,
                        variant,
                        fields,
                    },
                    span,
                ))
            }
            _ => Err(self.error(
                tero_rules::notation::GRAMMAR,
                dot.span,
                format!(
                    "expected a member name after `{}.`, found {}",
                    owner.text,
                    describe(token)
                ),
            )),
        }
    }

    pub(crate) fn parse_field_inits(&mut self, policy: SpreadPolicy) -> PResult<Vec<FieldInit>> {
        let (fields, _) = self.parse_list(Punct::RBrace, Trailing::Allowed, |parser| {
            parser.parse_field_init()
        })?;
        let spreads: Vec<(usize, Span)> = fields
            .iter()
            .enumerate()
            .filter_map(|(index, field)| match field {
                FieldInit::Spread { span, .. } => Some((index, *span)),
                FieldInit::Field { .. } => None,
            })
            .collect();
        match policy {
            SpreadPolicy::Record => {
                if (spreads.len() > 1 || spreads.first().is_some_and(|(index, _)| *index != 0))
                    && let Some((_, span)) = spreads.last()
                {
                    self.soft_undecided(
                        tero_rules::types::record::spread::FORM,
                        *span,
                        "a spread that is not the only one, or not first, in a record value",
                    );
                }
            }
            SpreadPolicy::Variant => {
                if let Some((_, span)) = spreads.first() {
                    self.soft_undecided(
                        tero_rules::types::variant::SPREAD,
                        *span,
                        "a spread in a variant value",
                    );
                }
            }
            SpreadPolicy::Free => {}
        }
        Ok(fields)
    }

    fn parse_field_init(&mut self) -> PResult<FieldInit> {
        if let Some(ellipsis) = self.eat_punct(Punct::Ellipsis) {
            let value = self.parse_expression()?;
            let span = ellipsis.span.to(value.span);
            return Ok(FieldInit::Spread { value, span });
        }
        let name = self.expect_field_name("a field name", tero_rules::types::record::BUILD)?;
        let value = if self.eat_punct(Punct::Colon).is_some() {
            Some(self.parse_expression()?)
        } else {
            None
        };
        Ok(FieldInit::Field { name, value })
    }

    fn parse_array(&mut self) -> PResult<Expr> {
        let open = self.bump();
        let (items, _) = self.parse_list(Punct::RBracket, Trailing::Allowed, |parser| {
            if let Some(ellipsis) = parser.eat_punct(Punct::Ellipsis) {
                let value = parser.parse_expression()?;
                let span = ellipsis.span.to(value.span);
                Ok(ArrayItem::Spread { value, span })
            } else {
                Ok(ArrayItem::Item(parser.parse_expression()?))
            }
        })?;
        let spreads: Vec<Span> = items
            .iter()
            .filter_map(|item| match item {
                ArrayItem::Spread { span, .. } => Some(*span),
                ArrayItem::Item(_) => None,
            })
            .collect();
        if spreads.len() > 1 {
            self.soft_undecided(
                tero_rules::types::array::spread::COUNT,
                spreads[1],
                "more than one spread in an array value",
            );
        }
        let span = self.span_from(open.span);
        Ok(self.make_expr(ExprKind::Array(items), span))
    }

    fn reject_collection_spread(&mut self) -> PResult<()> {
        if let Some(ellipsis) = self.eat_punct(Punct::Ellipsis) {
            return Err(self.error_undecided(
                tero_rules::types::array::spread::COUNT,
                ellipsis.span,
                "a spread in a map or set value",
            ));
        }
        Ok(())
    }

    fn parse_map(&mut self) -> PResult<Expr> {
        let open = self.bump();
        let (entries, _) = self.parse_list(Punct::RBrace, Trailing::Allowed, |parser| {
            parser.reject_collection_spread()?;
            let key = parser.parse_expression()?;
            parser.expect_punct(
                Punct::Colon,
                tero_rules::types::array::LITERAL,
                "`:` and the value of the map entry",
            )?;
            let value = parser.parse_expression()?;
            Ok(MapEntry { key, value })
        })?;
        let span = self.span_from(open.span);
        Ok(self.make_expr(ExprKind::Map(entries), span))
    }

    fn parse_set(&mut self) -> PResult<Expr> {
        let open = self.bump();
        let (items, _) = self.parse_list(Punct::RBracket, Trailing::Allowed, |parser| {
            parser.reject_collection_spread()?;
            parser.parse_expression()
        })?;
        let span = self.span_from(open.span);
        Ok(self.make_expr(ExprKind::Set(items), span))
    }

    pub(crate) fn parse_match(&mut self, outcome: bool) -> PResult<MatchExpr> {
        let start = self.bump();
        let mut scrutinees = Vec::new();
        loop {
            let scrutinee = self.with_flags(
                Flags {
                    no_struct: true,
                    arrow_follows: false,
                },
                |parser| parser.parse_expression(),
            )?;
            scrutinees.push(scrutinee);
            if self.eat_punct(Punct::Comma).is_none() {
                break;
            }
        }
        self.expect_punct(
            Punct::LBrace,
            tero_rules::notation::GRAMMAR,
            "`{` and the arms of the match",
        )?;
        let (arms, _) = self.parse_list(Punct::RBrace, Trailing::Allowed, |parser| {
            parser.parse_arm(outcome)
        })?;
        if arms.is_empty() {
            return Err(self.error(
                tero_rules::notation::GRAMMAR,
                start.span.to(self.previous().span),
                "a match needs at least one arm".to_string(),
            ));
        }
        Ok(MatchExpr {
            scrutinees,
            arms,
            span: self.span_from(start.span),
        })
    }

    pub(crate) fn parse_arm(&mut self, outcome: bool) -> PResult<Arm> {
        let start = self.peek().span;
        let mut patterns = Vec::new();
        loop {
            patterns.push(self.parse_pattern()?);
            if self.eat_punct(Punct::Comma).is_none() {
                break;
            }
        }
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
            tero_rules::matching::guard::FORM,
            "`=>` and the value of the arm",
        )?;
        let body = if outcome && !self.at_punct(Punct::LBrace) {
            Body::Expr(Box::new(self.parse_outcome(false)?))
        } else {
            self.parse_body()?
        };
        Ok(Arm {
            patterns,
            guard,
            body,
            span: self.span_from(start),
        })
    }

    fn at_binary_operator(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Punct(
                Punct::Plus
                    | Punct::Minus
                    | Punct::Star
                    | Punct::Slash
                    | Punct::EqEq
                    | Punct::NotEq
                    | Punct::Less
                    | Punct::LessEq
                    | Punct::Greater
                    | Punct::GreaterEq
            ) | TokenKind::Keyword(Keyword::And | Keyword::Or)
        )
    }

    fn parse_pipe(&mut self, head: Expr, head_reach: usize) -> PResult<Expr> {
        let first_bar = self.peek().span;
        let mut steps = Vec::new();
        let mut reach = head_reach;
        while self.eat_punct(Punct::PipeArrow).is_some() {
            let (step, step_reach) = self.measured(|parser| parser.parse_pipe_step())?;
            reach = reach.max(step_reach);
            steps.push(step);
        }
        self.raise_to(self.depth + 1 + reach)?;
        if steps.len() < 2 {
            self.soft(
                tero_rules::expressions::pipe::TWO_STEPS,
                first_bar,
                "a pipe has at least two steps: write a single step as a call",
            );
        }
        if self.at_binary_operator() {
            let span = self.peek().span;
            return Err(self.error(
                tero_rules::expressions::precedence::PIPE_STEP,
                span,
                "an operator after a pipe step makes the step more than a call: name the pipe's value with `let` first",
            ));
        }
        let span = head.span.to(steps[steps.len() - 1].span);
        Ok(self.make_expr(
            ExprKind::Pipe {
                head: Box::new(head),
                steps,
            },
            span,
        ))
    }

    fn parse_pipe_step(&mut self) -> PResult<Expr> {
        let saved_in_step = std::mem::replace(&mut self.in_step, true);
        let saved_count = std::mem::replace(&mut self.placeholders, 0);
        let result = self.parse_postfix();
        let total = self.placeholders;
        self.in_step = saved_in_step;
        self.placeholders = saved_count;
        let step = result?;
        self.check_pipe_step(&step, total)?;
        Ok(step)
    }

    fn check_pipe_step(&mut self, step: &Expr, total: u32) -> PResult<()> {
        let call = pipe_step_call(step);
        let Some(call) = call else {
            return Err(self.error(
                tero_rules::expressions::pipe::STEPS,
                step.span,
                "a pipe step is a complete call, which may be marked with `try` or `catch`",
            ));
        };
        let direct = call
            .args
            .iter()
            .filter(|argument| matches!(argument.kind, ExprKind::Placeholder))
            .count() as u32;
        if total == 0 {
            self.soft(
                tero_rules::expressions::pipe::PLACEHOLDER,
                step.span,
                "this pipe step has no `%`: write `%` where the value from the step before goes",
            );
        } else if direct > 1 && total == direct {
            self.soft(
                tero_rules::expressions::pipe::PLACEHOLDER,
                step.span,
                "this pipe step has `%` more than once: write `%` exactly once",
            );
        } else if total > direct || direct == 0 {
            self.soft(
                tero_rules::expressions::pipe::PLACEHOLDER_DEPTH,
                step.span,
                "`%` stands only as a whole argument of the step's call, not inside a nested call, a field access or a function value",
            );
        }
        Ok(())
    }

    pub(crate) fn parse_call_operand(&mut self, mark: &str) -> PResult<Expr> {
        let operand = self.parse_primary()?;
        if matches!(operand.kind, ExprKind::Call(_)) {
            Ok(operand)
        } else {
            Err(self.error(
                tero_rules::failures::keyword::SCOPE,
                operand.span,
                format!("`{mark}` stands before one call, and this is not a call"),
            ))
        }
    }

    fn parse_try(&mut self) -> PResult<Expr> {
        let try_token = self.bump();
        let call = match self.peek().kind {
            TokenKind::Keyword(Keyword::With) => {
                return Err(self.error(
                    tero_rules::capabilities::with::FAILS_FORM,
                    try_token.span.to(self.peek().span),
                    "`try` goes between `with` and the handler call: write `with try handler(...)`",
                ));
            }
            TokenKind::Punct(Punct::LBrace) => {
                return Err(self.error(
                    tero_rules::failures::keyword::SCOPE,
                    try_token.span.to(self.peek().span),
                    "`try` is a mark, not a scope: it stands before one call and never before a block",
                ));
            }
            TokenKind::Keyword(Keyword::Catch) => {
                if self.nth_is_punct(1, Punct::LBrace) {
                    return Err(self.error(
                        tero_rules::failures::keyword::SCOPE,
                        try_token.span.to(self.nth(1).span),
                        "`try` is a mark, not a scope: it stands before one call and never before a block",
                    ));
                }
                self.parse_catch()?
            }
            _ => self.parse_call_operand("try")?,
        };
        let otherwise = if self.eat_keyword(Keyword::Else).is_some() {
            let handler = self.parse_primary()?;
            if !matches!(handler.kind, ExprKind::Function { .. }) {
                return Err(self.error(
                    tero_rules::failures::r#try::ELSE,
                    handler.span,
                    "`else` after `try` takes a function value: write `else (error) => value`",
                ));
            }
            Some(Box::new(handler))
        } else {
            None
        };
        let span = self.span_from(try_token.span);
        Ok(self.make_expr(
            ExprKind::Try {
                call: Box::new(call),
                otherwise,
            },
            span,
        ))
    }

    fn parse_catch(&mut self) -> PResult<Expr> {
        let catch_token = self.bump();
        if self.at_keyword(Keyword::With) {
            return Err(self.error(
                tero_rules::capabilities::with::FAILS_FORM,
                catch_token.span.to(self.peek().span),
                "`catch` can't apply to `with`",
            ));
        }
        if self.at_punct(Punct::LBrace) {
            let block = self.parse_block()?;
            let span = catch_token.span.to(block.span);
            return Ok(self.make_expr(ExprKind::CatchBlock(block), span));
        }
        let mut failures = Vec::new();
        if self.at_punct(Punct::Less) {
            let less = self.peek();
            if less.space_before {
                self.soft(
                    tero_rules::lexical::token::ANGLE,
                    less.span,
                    "the type list of `catch` follows the keyword with no space",
                );
            }
            self.bump();
            loop {
                failures.push(self.parse_type()?);
                if self.eat_punct(Punct::Bar).is_none() {
                    break;
                }
            }
            self.expect_punct(
                Punct::Greater,
                tero_rules::failures::catch::SOME,
                "`>` to close the type list of `catch`",
            )?;
        }
        let call = self.parse_call_operand("catch")?;
        let span = self.span_from(catch_token.span);
        Ok(self.make_expr(
            ExprKind::Catch {
                failures,
                call: Box::new(call),
            },
            span,
        ))
    }

    fn parse_fail(&mut self) -> PResult<Expr> {
        let fail_token = self.bump();
        let value = self.parse_expression()?;
        let span = fail_token.span.to(value.span);
        Ok(self.make_expr(ExprKind::Fail(Box::new(value)), span))
    }

    fn parse_with_expression(&mut self) -> PResult<Expr> {
        let start = self.peek().span;
        let clause = self.parse_with_clause()?;
        if !self.at_punct(Punct::LBrace) {
            return Err(self.unexpected(
                tero_rules::capabilities::with::BLOCK,
                "a block after the handler call of `with`",
            ));
        }
        let body: Block = self.parse_block()?;
        let span = start.to(body.span);
        Ok(self.make_expr(ExprKind::With { clause, body }, span))
    }
}

fn pipe_step_call(step: &Expr) -> Option<&Call> {
    match &step.kind {
        ExprKind::Call(call) => Some(call),
        ExprKind::Try { call, .. } => pipe_step_call(call),
        ExprKind::Catch { call, .. } => pipe_step_call(call),
        _ => None,
    }
}
