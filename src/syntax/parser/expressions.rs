use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::syntax::ast;
use crate::syntax::token::{StringSegment, Token, TokenKind};

use super::{MAX_EXPRESSION_NESTING, ParseResult, Parser, body_span, is_upper_name};

impl Parser<'_> {
    pub(super) fn parse_expression(&mut self) -> ParseResult<ast::Expression> {
        if self.nesting >= MAX_EXPRESSION_NESTING {
            return Err(Diagnostic::new(
                "this expression nests too deeply",
                self.peek().span,
            ));
        }
        self.nesting += 1;
        let result = self.parse_expression_body();
        self.nesting -= 1;
        result
    }

    fn parse_expression_body(&mut self) -> ParseResult<ast::Expression> {
        let state = self.parse_pipe()?;
        if self.accept(TokenKind::Then).is_some() {
            let action = self.parse_pipe()?;
            let span = state.span.to(action.span);
            return Ok(self.new_expression(
                ast::ExpressionKind::Then {
                    state: Box::new(state),
                    action: Box::new(action),
                },
                span,
            ));
        }
        Ok(state)
    }

    pub(super) fn new_expression(
        &mut self,
        kind: ast::ExpressionKind,
        span: Span,
    ) -> ast::Expression {
        ast::Expression {
            id: self.next_id(),
            kind,
            span,
        }
    }

    pub(super) fn parse_pipe(&mut self) -> ParseResult<ast::Expression> {
        let head = self.parse_logic()?;
        let mut steps = Vec::new();
        while self.at(TokenKind::Pipe) {
            self.advance();
            steps.push(self.parse_pipe_step()?);
        }
        if steps.is_empty() {
            return Ok(head);
        }
        let span = head
            .span
            .to(steps.last().map_or(head.span, |step| step.span));
        Ok(self.new_expression(
            ast::ExpressionKind::Pipe {
                head: Box::new(head),
                steps,
            },
            span,
        ))
    }

    pub(super) fn parse_pipe_step(&mut self) -> ParseResult<ast::PipeStep> {
        let start = self.peek().span;
        let callee = self.parse_callee()?;
        if !self.at(TokenKind::LeftParenthesis) {
            return Err(Diagnostic::new(
                "every pipe step has parentheses: `|> Array.sum()`",
                start,
            ));
        }
        let (arguments, close) = self.parse_call_arguments()?;
        Ok(ast::PipeStep {
            id: self.next_id(),
            callee,
            arguments,
            span: start.to(close),
        })
    }

    pub(super) fn parse_callee(&mut self) -> ParseResult<ast::Callee> {
        let name = self.expect_identifier("a function name")?;
        if !is_upper_name(&name.name) {
            return Ok(ast::Callee::Name(name));
        }
        let type_arguments = if self.at(TokenKind::Less) {
            self.parse_type_arguments()?
        } else {
            Vec::new()
        };
        if self.accept(TokenKind::Dot).is_some() {
            let member = self.expect_identifier("a function name")?;
            Ok(ast::Callee::Qualified {
                namespace: name,
                type_arguments,
                name: member,
            })
        } else if type_arguments.is_empty() {
            Ok(ast::Callee::Constructor(name))
        } else {
            Err(self.expected("`.`"))
        }
    }

    pub(super) fn parse_call_arguments(&mut self) -> ParseResult<(Vec<ast::Expression>, Span)> {
        self.expect(TokenKind::LeftParenthesis, "`(`")?;
        let arguments =
            self.parse_comma_list(TokenKind::RightParenthesis, Parser::parse_nested_expression)?;
        let close = self.expect(TokenKind::RightParenthesis, "`)`")?;
        Ok((arguments, close.span))
    }

    pub(super) fn parse_nested_expression(&mut self) -> ParseResult<ast::Expression> {
        self.with_braces_open(|parser| parser.parse_expression())
    }

    pub(super) fn parse_logic(&mut self) -> ParseResult<ast::Expression> {
        let mut left = self.parse_comparison()?;
        let mut chain: Option<ast::BinaryOperator> = None;
        loop {
            let operator = match self.peek().kind {
                TokenKind::AndAnd => ast::BinaryOperator::And,
                TokenKind::OrOr => ast::BinaryOperator::Or,
                _ => break,
            };
            let token = self.advance();
            if chain.is_some_and(|previous| previous != operator) {
                return Err(Diagnostic::new(
                    "`&&` and `||` can't be mixed without parentheses",
                    token.span,
                ));
            }
            chain = Some(operator);
            let right = self.parse_comparison()?;
            let span = left.span.to(right.span);
            left = self.new_expression(
                ast::ExpressionKind::Binary {
                    operator,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    pub(super) fn parse_comparison(&mut self) -> ParseResult<ast::Expression> {
        let left = self.parse_additive()?;
        if (self.at(TokenKind::Less) && self.peek_nth(1).kind == TokenKind::Less)
            || (self.at(TokenKind::Greater) && self.peek_nth(1).kind == TokenKind::Greater)
        {
            return Err(Diagnostic::new(
                "Tero has no shift operators; use the bitwise functions in `Int`'s namespace",
                self.peek().span.to(self.peek_nth(1).span),
            ));
        }
        if self.at(TokenKind::TripleEquals) {
            return Err(Diagnostic::new(
                "Tero has no `===`; use `==`, which compares by value",
                self.peek().span,
            ));
        }
        let Some(operator) = comparison_operator(&self.peek().kind) else {
            return Ok(left);
        };
        self.advance();
        let right = self.parse_additive()?;
        if self.at(TokenKind::TripleEquals) {
            return Err(Diagnostic::new(
                "Tero has no `===`; use `==`, which compares by value",
                self.peek().span,
            ));
        }
        if comparison_operator(&self.peek().kind).is_some() {
            return Err(Diagnostic::new(
                "comparisons can't be chained; write `a < b && b < c`",
                self.peek().span,
            ));
        }
        let span = left.span.to(right.span);
        Ok(self.new_expression(
            ast::ExpressionKind::Binary {
                operator,
                left: Box::new(left),
                right: Box::new(right),
            },
            span,
        ))
    }

    pub(super) fn parse_additive(&mut self) -> ParseResult<ast::Expression> {
        let mut left = self.parse_multiplicative()?;
        loop {
            if matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus)
                && self.peek_nth(1).kind == TokenKind::Equals
            {
                return Err(compound_assignment_error(self.peek(), self.peek_nth(1)));
            }
            if self.at(TokenKind::Plus) && self.peek_nth(1).kind == TokenKind::Plus {
                return Err(Diagnostic::new(
                    "Tero has no `++`; write a new `let`",
                    self.peek().span.to(self.peek_nth(1).span),
                ));
            }
            let operator = match self.peek().kind {
                TokenKind::Plus => ast::BinaryOperator::Add,
                TokenKind::Minus => ast::BinaryOperator::Subtract,
                _ => break,
            };
            self.advance();
            let right = self.parse_multiplicative()?;
            let span = left.span.to(right.span);
            left = self.new_expression(
                ast::ExpressionKind::Binary {
                    operator,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    pub(super) fn parse_multiplicative(&mut self) -> ParseResult<ast::Expression> {
        let mut left = self.parse_unary()?;
        loop {
            if self.at(TokenKind::Star) && self.peek_nth(1).kind == TokenKind::Star {
                return Err(Diagnostic::new(
                    "Tero has no `**`; use `Int.power` or `Float.power`",
                    self.peek().span.to(self.peek_nth(1).span),
                ));
            }
            if matches!(self.peek().kind, TokenKind::Star | TokenKind::Slash)
                && self.peek_nth(1).kind == TokenKind::Equals
            {
                return Err(compound_assignment_error(self.peek(), self.peek_nth(1)));
            }
            let operator = match self.peek().kind {
                TokenKind::Star => ast::BinaryOperator::Multiply,
                TokenKind::Slash => ast::BinaryOperator::Divide,
                _ => break,
            };
            self.advance();
            let right = self.parse_unary()?;
            let span = left.span.to(right.span);
            left = self.new_expression(
                ast::ExpressionKind::Binary {
                    operator,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    pub(super) fn parse_unary(&mut self) -> ParseResult<ast::Expression> {
        if self.at(TokenKind::Minus) {
            match self.peek_nth(1).kind.clone() {
                TokenKind::Integer(text) => {
                    return self.parse_negative_literal(text, LiteralKind::Int);
                }
                TokenKind::Float(text) => {
                    return self.parse_negative_literal(text, LiteralKind::Float);
                }
                TokenKind::Decimal(text) => {
                    return self.parse_negative_literal(text, LiteralKind::Decimal);
                }
                _ => {}
            }
        }
        if self.at(TokenKind::Minus) || self.at(TokenKind::Bang) {
            let token = self.advance();
            let operator = if token.kind == TokenKind::Minus {
                ast::UnaryOperator::Negate
            } else {
                ast::UnaryOperator::Not
            };
            let operand = self.parse_unary()?;
            let span = token.span.to(operand.span);
            return Ok(self.new_expression(
                ast::ExpressionKind::Unary {
                    operator,
                    operand: Box::new(operand),
                },
                span,
            ));
        }
        self.parse_postfix()
    }

    fn parse_negative_literal(
        &mut self,
        text: String,
        kind: LiteralKind,
    ) -> ParseResult<ast::Expression> {
        let minus = self.advance();
        let literal = self.advance();
        let text = format!("-{text}");
        let kind = match kind {
            LiteralKind::Int => ast::ExpressionKind::Integer(text),
            LiteralKind::Float => ast::ExpressionKind::Float(text),
            LiteralKind::Decimal => ast::ExpressionKind::Decimal(text),
        };
        Ok(self.new_expression(kind, minus.span.to(literal.span)))
    }

    pub(super) fn parse_postfix(&mut self) -> ParseResult<ast::Expression> {
        let mut expression = self.parse_primary()?;
        while self.at(TokenKind::Dot) {
            self.advance();
            let field = self.expect_identifier("a field name")?;
            let span = expression.span.to(field.span);
            if self.at(TokenKind::LeftParenthesis) {
                return Err(Diagnostic::new(
                    "Tero has no method calls; call the namespace function instead, such as `Array.length(xs)`",
                    span.to(self.peek().span),
                ));
            }
            expression = self.new_expression(
                ast::ExpressionKind::Field {
                    record: Box::new(expression),
                    field,
                },
                span,
            );
        }
        Ok(expression)
    }

    pub(super) fn parse_primary(&mut self) -> ParseResult<ast::Expression> {
        let token = self.peek().clone();
        match &token.kind {
            TokenKind::Integer(text) => {
                self.advance();
                Ok(self.new_expression(ast::ExpressionKind::Integer(text.clone()), token.span))
            }
            TokenKind::Float(text) => {
                self.advance();
                Ok(self.new_expression(ast::ExpressionKind::Float(text.clone()), token.span))
            }
            TokenKind::Decimal(text) => {
                self.advance();
                Ok(self.new_expression(ast::ExpressionKind::Decimal(text.clone()), token.span))
            }
            TokenKind::String(segments) => {
                self.advance();
                Ok(self.parse_string_expression(segments.clone(), token.span))
            }
            TokenKind::True => {
                self.advance();
                Ok(self.new_expression(ast::ExpressionKind::Boolean(true), token.span))
            }
            TokenKind::False => {
                self.advance();
                Ok(self.new_expression(ast::ExpressionKind::Boolean(false), token.span))
            }
            TokenKind::Identifier(name) => {
                self.advance();
                let name = name.clone();
                self.parse_identifier_primary(name, token.span)
            }
            TokenKind::LeftParenthesis => self.parse_parenthesized_or_lambda(),
            TokenKind::LeftBrace => self.parse_record_expression(None),
            TokenKind::LeftBracket => self.parse_element_literal(
                TokenKind::LeftBracket,
                "`[`",
                TokenKind::RightBracket,
                "`]`",
                CollectionKind::Array,
            ),
            TokenKind::HashBrace => self.parse_map_literal(),
            TokenKind::HashBracket => self.parse_element_literal(
                TokenKind::HashBracket,
                "`#[`",
                TokenKind::RightBracket,
                "`]`",
                CollectionKind::Set,
            ),
            TokenKind::Match => self.parse_match(),
            TokenKind::With => self.parse_with_expression(),
            TokenKind::Abort => self.parse_abort(),
            TokenKind::TripleEquals => Err(Diagnostic::new(
                "Tero has no `===`; use `==`, which compares by value",
                token.span,
            )),
            _ => Err(self.expected("an expression")),
        }
    }

    pub(super) fn parse_identifier_primary(
        &mut self,
        name: String,
        span: Span,
    ) -> ParseResult<ast::Expression> {
        if is_upper_name(&name) {
            self.parse_upper_primary(name, span)
        } else {
            self.parse_lower_primary(name, span)
        }
    }

    pub(super) fn parse_lower_primary(
        &mut self,
        name: String,
        span: Span,
    ) -> ParseResult<ast::Expression> {
        let identifier = ast::Identifier { name, span };
        if self.at(TokenKind::FatArrow) && !self.fat_arrow_closes_expression {
            self.advance();
            let body = self.parse_body()?;
            let pattern = ast::Pattern {
                id: self.next_id(),
                kind: ast::PatternKind::Binding(identifier),
                span,
            };
            let end = body_span(&body);
            let lambda = ast::Lambda {
                parameters: vec![pattern],
                body,
            };
            return Ok(self.new_expression(ast::ExpressionKind::Lambda(lambda), span.to(end)));
        }
        if self.at(TokenKind::LeftParenthesis) {
            let (arguments, close) = self.parse_call_arguments()?;
            return Ok(self.new_expression(
                ast::ExpressionKind::Call {
                    callee: ast::Callee::Name(identifier),
                    arguments,
                },
                span.to(close),
            ));
        }
        Ok(self.new_expression(ast::ExpressionKind::Name(identifier), span))
    }

    pub(super) fn parse_upper_primary(
        &mut self,
        name: String,
        span: Span,
    ) -> ParseResult<ast::Expression> {
        let identifier = ast::Identifier { name, span };
        if self.at(TokenKind::Less) {
            let type_arguments = self.parse_type_arguments()?;
            self.expect(TokenKind::Dot, "`.`")?;
            let member = self.expect_identifier("a function name")?;
            let (arguments, close) = self.parse_call_arguments()?;
            return Ok(self.new_expression(
                ast::ExpressionKind::Call {
                    callee: ast::Callee::Qualified {
                        namespace: identifier,
                        type_arguments,
                        name: member,
                    },
                    arguments,
                },
                span.to(close),
            ));
        }
        if self.accept(TokenKind::Dot).is_some() {
            let member = self.expect_identifier("a function name")?;
            let member_span = member.span;
            if self.at(TokenKind::LeftParenthesis) {
                let (arguments, close) = self.parse_call_arguments()?;
                return Ok(self.new_expression(
                    ast::ExpressionKind::Call {
                        callee: ast::Callee::Qualified {
                            namespace: identifier,
                            type_arguments: Vec::new(),
                            name: member,
                        },
                        arguments,
                    },
                    span.to(close),
                ));
            }
            return Ok(self.new_expression(
                ast::ExpressionKind::Qualified {
                    namespace: identifier,
                    name: member,
                },
                span.to(member_span),
            ));
        }
        if self.at(TokenKind::LeftParenthesis) {
            self.advance();
            let argument = self.parse_nested_expression()?;
            let close = self.expect(TokenKind::RightParenthesis, "`)`")?;
            return Ok(self.new_expression(
                ast::ExpressionKind::Call {
                    callee: ast::Callee::Constructor(identifier),
                    arguments: vec![argument],
                },
                span.to(close.span),
            ));
        }
        if self.at(TokenKind::LeftBrace) && !self.braces_close_expression {
            return self.parse_record_expression(Some(identifier));
        }
        Ok(self.new_expression(ast::ExpressionKind::Constructor(identifier), span))
    }

    pub(super) fn parse_string_expression(
        &mut self,
        segments: Vec<StringSegment>,
        span: Span,
    ) -> ast::Expression {
        let mut parts = Vec::new();
        for segment in segments {
            match segment {
                StringSegment::Literal(text) => parts.push(ast::StringPart::Literal(text)),
                StringSegment::Interpolation(names) => {
                    let mut names = names.into_iter();
                    let first = names.next().expect("an interpolation holds a name");
                    let mut expression = self.new_expression(
                        ast::ExpressionKind::Name(ast::Identifier {
                            name: first.name,
                            span: first.span,
                        }),
                        first.span,
                    );
                    for name in names {
                        let identifier = ast::Identifier {
                            name: name.name,
                            span: name.span,
                        };
                        let field_span = expression.span.to(identifier.span);
                        expression = self.new_expression(
                            ast::ExpressionKind::Field {
                                record: Box::new(expression),
                                field: identifier,
                            },
                            field_span,
                        );
                    }
                    parts.push(ast::StringPart::Interpolation(expression));
                }
            }
        }
        self.new_expression(ast::ExpressionKind::String(parts), span)
    }

    pub(super) fn parse_parenthesized_or_lambda(&mut self) -> ParseResult<ast::Expression> {
        if self.parenthesis_opens_lambda() {
            return self.parse_parenthesized_lambda();
        }
        let open = self.expect(TokenKind::LeftParenthesis, "`(`")?;
        if let Some(close) = self.accept(TokenKind::RightParenthesis) {
            return Ok(self.new_expression(ast::ExpressionKind::Unit, open.span.to(close.span)));
        }
        let expression = self.parse_nested_expression()?;
        self.expect(TokenKind::RightParenthesis, "`)`")?;
        Ok(expression)
    }

    pub(super) fn parenthesis_opens_lambda(&self) -> bool {
        if self.fat_arrow_closes_expression {
            return false;
        }
        let mut depth = 0usize;
        let mut index = self.position;
        while index < self.tokens.len() {
            match self.tokens[index].kind {
                TokenKind::LeftParenthesis => depth += 1,
                TokenKind::RightParenthesis => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                    if depth == 0 {
                        return matches!(
                            self.tokens.get(index + 1).map(|token| &token.kind),
                            Some(TokenKind::FatArrow)
                        );
                    }
                }
                TokenKind::EndOfFile => return false,
                _ => {}
            }
            index += 1;
        }
        false
    }

    pub(super) fn parse_parenthesized_lambda(&mut self) -> ParseResult<ast::Expression> {
        let open = self.expect(TokenKind::LeftParenthesis, "`(`")?;
        let patterns = self.parse_comma_list(TokenKind::RightParenthesis, Parser::parse_pattern)?;
        self.expect(TokenKind::RightParenthesis, "`)`")?;
        let arrow = self.expect(TokenKind::FatArrow, "`=>`")?;
        if patterns.len() == 1 && matches!(patterns[0].kind, ast::PatternKind::Binding(_)) {
            return Err(Diagnostic::new(
                "write a single parameter without parentheses: `x => ...`",
                open.span.to(arrow.span),
            ));
        }
        let body = self.parse_body()?;
        let end = body_span(&body);
        let lambda = ast::Lambda {
            parameters: patterns,
            body,
        };
        Ok(self.new_expression(ast::ExpressionKind::Lambda(lambda), open.span.to(end)))
    }

    pub(super) fn parse_body(&mut self) -> ParseResult<ast::Body> {
        if self.at(TokenKind::LeftBrace) {
            if self.brace_starts_record() {
                return Err(block_body_error(self.peek().span));
            }
            return Ok(ast::Body::Block(self.parse_block()?));
        }
        if self.parenthesized_record_starts() {
            return Err(block_body_error(self.peek().span));
        }
        Ok(ast::Body::Expression(Box::new(self.parse_expression()?)))
    }

    pub(super) fn parse_record_expression(
        &mut self,
        name: Option<ast::Identifier>,
    ) -> ParseResult<ast::Expression> {
        if name.is_none() && self.brace_starts_block() {
            return Err(Diagnostic::new(
                "a bare block is not a value; use `with h() { ... }` to limit a handler",
                self.peek().span,
            ));
        }
        let open = self.expect(TokenKind::LeftBrace, "`{`")?;
        let fields =
            self.parse_comma_list(TokenKind::RightBrace, Parser::parse_field_initializer)?;
        let close = self.expect(TokenKind::RightBrace, "`}`")?;
        let start = name
            .as_ref()
            .map_or(open.span, |identifier| identifier.span);
        Ok(self.new_expression(
            ast::ExpressionKind::Record { name, fields },
            start.to(close.span),
        ))
    }

    pub(super) fn parse_field_initializer(&mut self) -> ParseResult<ast::FieldInitializer> {
        if self.accept(TokenKind::Ellipsis).is_some() {
            return Ok(ast::FieldInitializer::Spread(
                self.parse_nested_expression()?,
            ));
        }
        let name = self.expect_identifier("a field name")?;
        if self.accept(TokenKind::Colon).is_some() {
            let value = self.parse_nested_expression()?;
            return Ok(ast::FieldInitializer::Field { name, value });
        }
        let value = self.new_expression(ast::ExpressionKind::Name(name.clone()), name.span);
        Ok(ast::FieldInitializer::Field { name, value })
    }

    pub(super) fn parse_element_literal(
        &mut self,
        open_kind: TokenKind,
        open_text: &str,
        close_kind: TokenKind,
        close_text: &str,
        collection: CollectionKind,
    ) -> ParseResult<ast::Expression> {
        let open = self.expect(open_kind, open_text)?;
        let elements = self.parse_comma_list(close_kind.clone(), Parser::parse_element)?;
        let close = self.expect(close_kind, close_text)?;
        let kind = match collection {
            CollectionKind::Array => ast::ExpressionKind::Array(elements),
            CollectionKind::Set => ast::ExpressionKind::Set(elements),
        };
        Ok(self.new_expression(kind, open.span.to(close.span)))
    }

    pub(super) fn parse_element(&mut self) -> ParseResult<ast::Element> {
        if self.accept(TokenKind::Ellipsis).is_some() {
            return Ok(ast::Element::Spread(self.parse_nested_expression()?));
        }
        Ok(ast::Element::Item(self.parse_nested_expression()?))
    }

    pub(super) fn parse_map_literal(&mut self) -> ParseResult<ast::Expression> {
        let open = self.expect(TokenKind::HashBrace, "`#{`")?;
        let mut elements = Vec::new();
        while !self.at(TokenKind::RightBrace) {
            if self.accept(TokenKind::Ellipsis).is_some() {
                elements.push(ast::MapElement::Spread(self.parse_nested_expression()?));
            } else {
                let key = self.parse_nested_expression()?;
                self.expect(TokenKind::Colon, "`:`")?;
                let value = self.parse_nested_expression()?;
                elements.push(ast::MapElement::Entry { key, value });
            }
            if self.accept(TokenKind::Comma).is_none() {
                break;
            }
        }
        let close = self.expect(TokenKind::RightBrace, "`}`")?;
        Ok(self.new_expression(ast::ExpressionKind::Map(elements), open.span.to(close.span)))
    }

    pub(super) fn parse_match(&mut self) -> ParseResult<ast::Expression> {
        let keyword = self.expect(TokenKind::Match, "`match`")?;
        let mut scrutinees = Vec::new();
        loop {
            let scrutinee = self.with_braces_closed(|parser| parser.parse_expression())?;
            scrutinees.push(scrutinee);
            if self.accept(TokenKind::Comma).is_none() {
                break;
            }
            if self.at(TokenKind::LeftBrace) {
                break;
            }
        }
        self.expect(TokenKind::LeftBrace, "`{`")?;
        if self.at(TokenKind::RightBrace) {
            return Err(self.expected("a pattern"));
        }
        let mut arms = Vec::new();
        while !self.at(TokenKind::RightBrace) {
            arms.push(self.parse_match_arm()?);
        }
        let close = self.expect(TokenKind::RightBrace, "`}`")?;
        Ok(self.new_expression(
            ast::ExpressionKind::Match { scrutinees, arms },
            keyword.span.to(close.span),
        ))
    }

    pub(super) fn parse_match_arm(&mut self) -> ParseResult<ast::MatchArm> {
        let start = self.peek().span;
        let mut patterns = vec![self.parse_pattern()?];
        while self.accept(TokenKind::Comma).is_some() {
            if self.at(TokenKind::FatArrow) || self.at(TokenKind::When) {
                break;
            }
            patterns.push(self.parse_pattern()?);
        }
        let guard = if self.accept(TokenKind::When).is_some() {
            Some(self.with_fat_arrow_closed(|parser| parser.parse_expression())?)
        } else {
            None
        };
        self.expect(TokenKind::FatArrow, "`=>`")?;
        let body = self.parse_body()?;
        let end = body_span(&body);
        if self.accept(TokenKind::Comma).is_none() {
            return Err(Diagnostic::new(
                "expected `,` after this match arm",
                self.peek().span,
            ));
        }
        Ok(ast::MatchArm {
            id: self.next_id(),
            patterns,
            guard,
            body,
            span: start.to(end),
        })
    }

    pub(super) fn parse_with_expression(&mut self) -> ParseResult<ast::Expression> {
        let keyword = self.expect(TokenKind::With, "`with`")?;
        let first = self.parse_handler_application()?;
        self.parse_with_expression_after(keyword.span, first)
    }

    pub(super) fn parse_with_expression_after(
        &mut self,
        start: Span,
        first: ast::HandlerApplication,
    ) -> ParseResult<ast::Expression> {
        let mut handlers = vec![first];
        while self.accept(TokenKind::Comma).is_some() {
            if self.at(TokenKind::LeftBrace) {
                break;
            }
            handlers.push(self.parse_handler_application()?);
        }
        if self.at(TokenKind::Semicolon) {
            return Err(Diagnostic::new(
                "the line form of `with` holds one handler; write one `with` line for each",
                start.to(self.peek().span),
            ));
        }
        let body = self.parse_block()?;
        let span = start.to(body.span);
        Ok(self.new_expression(ast::ExpressionKind::With { handlers, body }, span))
    }

    pub(super) fn parse_handler_application(&mut self) -> ParseResult<ast::HandlerApplication> {
        let handler = self.expect_identifier("a handler name")?;
        let type_arguments = if self.at(TokenKind::Less) {
            self.parse_type_arguments()?
        } else {
            Vec::new()
        };
        let (arguments, close) = self.parse_call_arguments()?;
        Ok(ast::HandlerApplication {
            id: self.next_id(),
            span: handler.span.to(close),
            handler,
            type_arguments,
            arguments,
        })
    }

    pub(super) fn parse_abort(&mut self) -> ParseResult<ast::Expression> {
        let keyword = self.expect(TokenKind::Abort, "`abort`")?;
        self.expect(TokenKind::LeftParenthesis, "`(`")?;
        let value = self.parse_nested_expression()?;
        let close = self.expect(TokenKind::RightParenthesis, "`)`")?;
        Ok(self.new_expression(
            ast::ExpressionKind::Abort(Box::new(value)),
            keyword.span.to(close.span),
        ))
    }
}

#[derive(Clone, Copy)]
pub(super) enum CollectionKind {
    Array,
    Set,
}

#[derive(Clone, Copy)]
enum LiteralKind {
    Int,
    Float,
    Decimal,
}

fn block_body_error(span: Span) -> Diagnostic {
    Diagnostic::new(
        "a body that starts with `{` is a block; write `x => { return { total: x }; }`",
        span,
    )
}

fn compound_assignment_error(operator: &Token, equals: &Token) -> Diagnostic {
    let symbol = match &operator.kind {
        TokenKind::Plus => "+",
        TokenKind::Minus => "-",
        TokenKind::Star => "*",
        TokenKind::Slash => "/",
        _ => "",
    };
    Diagnostic::new(
        format!("Tero has no `{symbol}=`; values never change; write a new `let`"),
        operator.span.to(equals.span),
    )
}

fn comparison_operator(kind: &TokenKind) -> Option<ast::BinaryOperator> {
    match kind {
        TokenKind::DoubleEquals => Some(ast::BinaryOperator::Equal),
        TokenKind::NotEquals => Some(ast::BinaryOperator::NotEqual),
        TokenKind::Less => Some(ast::BinaryOperator::Less),
        TokenKind::LessEqual => Some(ast::BinaryOperator::LessEqual),
        TokenKind::Greater => Some(ast::BinaryOperator::Greater),
        TokenKind::GreaterEqual => Some(ast::BinaryOperator::GreaterEqual),
        _ => None,
    }
}
