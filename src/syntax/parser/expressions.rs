use super::leaves::{is_leaf, require_leaf};
use super::{ParseResult, Parser, is_constructor_name};
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::syntax::ast::{
    BinaryOperator, Block, Callee, Expression, ExpressionKind, FieldInitializer, Identifier,
    LetStatement, MatchArm, PatternKind, PipeStep, ProvideStatement, Statement, TextPart,
};
use crate::syntax::token::{InterpolationName, TextSegment, TokenKind};

const CALL_ARGUMENTS: &str = "a call's arguments";

impl Parser {
    pub(super) fn parse_block(&mut self) -> ParseResult<Block> {
        let open = self.expect(TokenKind::LeftBrace)?.span;
        self.with_construct_allowed(true, |parser| {
            let mut statements = Vec::new();
            loop {
                if parser.check(&TokenKind::RightBrace) {
                    return Err(parser.block_without_result());
                }
                let statement = parser.parse_statement()?;
                if !parser.check(&TokenKind::RightBrace) {
                    parser.expect_line_end()?;
                    statements.push(statement);
                    continue;
                }
                let Statement::Expression(result) = statement else {
                    return Err(parser.block_without_result());
                };
                parser.advance();
                return Ok(Block {
                    statements,
                    result: Box::new(result),
                    span: parser.span_from(open),
                });
            }
        })
    }

    fn block_without_result(&self) -> Diagnostic {
        Diagnostic::new("a block must end with an expression", self.current().span)
    }

    fn parse_statement(&mut self) -> ParseResult<Statement> {
        match self.kind() {
            TokenKind::Let => self.parse_let().map(Statement::Let),
            TokenKind::Provide => self.parse_provide().map(Statement::Provide),
            _ => self.parse_expression().map(Statement::Expression),
        }
    }

    fn parse_let(&mut self) -> ParseResult<LetStatement> {
        let start = self.advance().span;
        let name = self.expect_identifier("a name for the value")?;
        self.expect(TokenKind::Equals)?;
        let value = self.parse_expression()?;
        Ok(LetStatement {
            id: self.fresh_id(),
            name,
            value,
            span: self.span_from(start),
        })
    }

    fn parse_provide(&mut self) -> ParseResult<ProvideStatement> {
        let start = self.advance().span;
        let handler = self.expect_identifier("a handler name")?;
        let type_arguments = self.parse_optional_type_arguments()?;
        let arguments = self.parse_call_arguments("a provide's arguments")?;
        Ok(ProvideStatement {
            id: self.fresh_id(),
            handler,
            type_arguments,
            arguments,
            span: self.span_from(start),
        })
    }

    pub(super) fn parse_expression(&mut self) -> ParseResult<Expression> {
        let head = self.parse_comparison()?;
        if !self.check(&TokenKind::Pipe) {
            return Ok(head);
        }
        if !is_leaf(&head) {
            return Err(Diagnostic::new("a pipe's head must be a leaf", head.span));
        }
        let mut steps = Vec::new();
        while self.accept(&TokenKind::Pipe) {
            steps.push(self.parse_pipe_step()?);
        }
        let span = self.span_from(head.span);
        if steps.len() < 2 {
            return Err(Diagnostic::new(
                "a pipe needs at least two steps; write a single call as `f(x)`",
                span,
            ));
        }
        Ok(self.expression(
            ExpressionKind::Pipe {
                head: Box::new(head),
                steps,
            },
            span,
        ))
    }

    fn parse_pipe_step(&mut self) -> ParseResult<PipeStep> {
        let name = self.expect_identifier("a function or operation name")?;
        let start = name.span;
        let callee = self.parse_callee(name)?;
        let arguments = self.parse_call_arguments(CALL_ARGUMENTS)?;
        Ok(PipeStep {
            id: self.fresh_id(),
            callee,
            arguments,
            span: self.span_from(start),
        })
    }

    fn parse_callee(&mut self, name: Identifier) -> ParseResult<Callee> {
        if !is_constructor_name(&name.name) {
            Ok(Callee::Function(name))
        } else if self.accept(&TokenKind::Dot) {
            let operation = self.expect_identifier("an operation name")?;
            Ok(Callee::Operation {
                effect: name,
                operation,
            })
        } else {
            Ok(Callee::Constructor(name))
        }
    }

    fn parse_call_arguments(&mut self, subject: &str) -> ParseResult<Vec<Expression>> {
        if !self.is_adjacent(&TokenKind::LeftParenthesis) {
            return Err(self.unexpected("`(` right after the name, on the same line"));
        }
        self.advance();
        self.with_construct_allowed(true, |parser| {
            parser.parse_separated(TokenKind::RightParenthesis, |parser| {
                let argument = parser.parse_expression()?;
                require_leaf(&argument, subject)?;
                Ok(argument)
            })
        })
    }

    fn parse_comparison(&mut self) -> ParseResult<Expression> {
        let left = self.parse_additive()?;
        let Some(operator) = comparison_operator(self.kind()) else {
            return Ok(left);
        };
        self.advance();
        let right = self.parse_additive()?;
        Ok(self.binary(operator, left, right))
    }

    fn parse_additive(&mut self) -> ParseResult<Expression> {
        self.parse_left_associative(Parser::parse_multiplicative, additive_operator)
    }

    fn parse_multiplicative(&mut self) -> ParseResult<Expression> {
        self.parse_left_associative(Parser::parse_postfix, multiplicative_operator)
    }

    fn parse_left_associative(
        &mut self,
        parse_operand: fn(&mut Self) -> ParseResult<Expression>,
        operator_for: fn(&TokenKind) -> Option<BinaryOperator>,
    ) -> ParseResult<Expression> {
        let mut left = parse_operand(self)?;
        while let Some(operator) = operator_for(self.kind()) {
            self.advance();
            let right = parse_operand(self)?;
            left = self.binary(operator, left, right);
        }
        Ok(left)
    }

    fn binary(
        &mut self,
        operator: BinaryOperator,
        left: Expression,
        right: Expression,
    ) -> Expression {
        let span = left.span.to(right.span);
        self.expression(
            ExpressionKind::Binary {
                operator,
                left: Box::new(left),
                right: Box::new(right),
            },
            span,
        )
    }

    fn parse_postfix(&mut self) -> ParseResult<Expression> {
        let mut expression = self.parse_primary()?;
        while self.accept(&TokenKind::Dot) {
            let field = self.expect_identifier("a field name")?;
            let span = expression.span.to(field.span);
            expression = self.expression(
                ExpressionKind::Field {
                    record: Box::new(expression),
                    field,
                },
                span,
            );
        }
        Ok(expression)
    }

    fn parse_primary(&mut self) -> ParseResult<Expression> {
        let token = self.current().clone();
        match token.kind {
            TokenKind::Integer(value) => Ok(self.simple_expression(ExpressionKind::Integer(value))),
            TokenKind::True => Ok(self.simple_expression(ExpressionKind::Boolean(true))),
            TokenKind::False => Ok(self.simple_expression(ExpressionKind::Boolean(false))),
            TokenKind::Text(segments) => {
                self.advance();
                Ok(self.text_expression(segments, token.span))
            }
            TokenKind::LeftParenthesis => self.parse_parenthesized(),
            TokenKind::LeftBrace => {
                let block = self.parse_block()?;
                let span = block.span;
                Ok(self.expression(ExpressionKind::Block(block), span))
            }
            TokenKind::Match => self.parse_match(),
            TokenKind::Abort => self.parse_abort(),
            TokenKind::Identifier(_) => self.parse_identifier_expression(),
            _ => Err(self.unexpected("an expression")),
        }
    }

    fn simple_expression(&mut self, kind: ExpressionKind) -> Expression {
        let span = self.advance().span;
        self.expression(kind, span)
    }

    fn text_expression(&mut self, segments: Vec<TextSegment>, span: Span) -> Expression {
        let parts = segments
            .into_iter()
            .map(|segment| match segment {
                TextSegment::Literal(text) => TextPart::Literal(text),
                TextSegment::Interpolation(names) => {
                    TextPart::Interpolation(self.interpolation_expression(names))
                }
            })
            .collect();
        self.expression(ExpressionKind::Text(parts), span)
    }

    fn interpolation_expression(&mut self, names: Vec<InterpolationName>) -> Expression {
        let mut names = names.into_iter();
        let first = names
            .next()
            .expect("the lexer emits at least one name per interpolation");
        let mut expression = self.expression(ExpressionKind::Name(first.name), first.span);
        for name in names {
            let span = expression.span.to(name.span);
            let field = Identifier {
                name: name.name,
                span: name.span,
            };
            expression = self.expression(
                ExpressionKind::Field {
                    record: Box::new(expression),
                    field,
                },
                span,
            );
        }
        expression
    }

    fn parse_parenthesized(&mut self) -> ParseResult<Expression> {
        let open = self.advance().span;
        if self.accept(&TokenKind::RightParenthesis) {
            return Ok(self.expression(ExpressionKind::Unit, self.span_from(open)));
        }
        let inner = self.with_construct_allowed(true, Parser::parse_expression)?;
        self.expect(TokenKind::RightParenthesis)?;
        Ok(inner)
    }

    fn parse_identifier_expression(&mut self) -> ParseResult<Expression> {
        let name = self.expect_identifier("a name")?;
        let start = name.span;
        let is_constructor = is_constructor_name(&name.name);
        let is_call = self.is_adjacent(&TokenKind::LeftParenthesis)
            || (is_constructor && self.check(&TokenKind::Dot));
        if is_call {
            let callee = self.parse_callee(name)?;
            let arguments = self.parse_call_arguments(CALL_ARGUMENTS)?;
            let span = self.span_from(start);
            return Ok(self.expression(ExpressionKind::Call { callee, arguments }, span));
        }
        if is_constructor && self.construct_allowed && self.is_adjacent(&TokenKind::LeftBrace) {
            return self.parse_construct(name);
        }
        if is_constructor {
            return Ok(self.expression(
                ExpressionKind::Construct {
                    constructor: name,
                    fields: Vec::new(),
                },
                start,
            ));
        }
        Ok(self.expression(ExpressionKind::Name(name.name), start))
    }

    fn parse_construct(&mut self, constructor: Identifier) -> ParseResult<Expression> {
        let start = constructor.span;
        self.advance();
        let fields = self.with_construct_allowed(true, |parser| {
            parser.parse_separated(TokenKind::RightBrace, Parser::parse_field_initializer)
        })?;
        let span = self.span_from(start);
        if fields.is_empty() {
            return Err(Diagnostic::new(
                "a record literal lists its fields; write a variant without a payload as `Name`",
                span,
            ));
        }
        Ok(self.expression(
            ExpressionKind::Construct {
                constructor,
                fields,
            },
            span,
        ))
    }

    fn parse_field_initializer(&mut self) -> ParseResult<FieldInitializer> {
        let name = self.expect_identifier("a field name")?;
        let value = if self.accept(&TokenKind::Colon) {
            let value = self.parse_expression()?;
            require_leaf(&value, "a constructor's field values")?;
            value
        } else {
            self.expression(ExpressionKind::Name(name.name.clone()), name.span)
        };
        Ok(FieldInitializer { name, value })
    }

    fn parse_abort(&mut self) -> ParseResult<Expression> {
        let start = self.advance().span;
        let mut arguments = self.parse_call_arguments("the arguments of abort")?;
        let span = self.span_from(start);
        match (arguments.pop(), arguments.is_empty()) {
            (Some(value), true) => {
                Ok(self.expression(ExpressionKind::Abort(Box::new(value)), span))
            }
            _ => Err(Diagnostic::new("abort takes exactly one value", span)),
        }
    }

    fn parse_match(&mut self) -> ParseResult<Expression> {
        let start = self.advance().span;
        let scrutinee = self.with_construct_allowed(false, Parser::parse_expression)?;
        self.expect(TokenKind::LeftBrace)?;
        let arms = self.with_construct_allowed(true, |parser| {
            let mut arms = Vec::new();
            loop {
                arms.push(parser.parse_arm()?);
                parser.expect_line_end()?;
                if parser.check(&TokenKind::RightBrace) {
                    return Ok(arms);
                }
            }
        })?;
        self.advance();
        let span = self.span_from(start);
        Ok(self.expression(
            ExpressionKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            span,
        ))
    }

    fn parse_arm(&mut self) -> ParseResult<MatchArm> {
        let pattern = self.parse_pattern()?;
        let guard = if self.check(&TokenKind::When) {
            if matches!(
                pattern.kind,
                PatternKind::Wildcard | PatternKind::Binding(_)
            ) {
                return Err(Diagnostic::new(
                    "a guard cannot follow `_` or a bare name; match on a Bool instead",
                    self.current().span,
                ));
            }
            self.advance();
            Some(self.parse_expression()?)
        } else {
            None
        };
        self.expect(TokenKind::Arrow)?;
        let body = self.parse_expression()?;
        let span = pattern.span.to(body.span);
        Ok(MatchArm {
            pattern,
            guard,
            body,
            span,
        })
    }
}

fn comparison_operator(kind: &TokenKind) -> Option<BinaryOperator> {
    match kind {
        TokenKind::DoubleEquals => Some(BinaryOperator::Equal),
        TokenKind::Less => Some(BinaryOperator::Less),
        TokenKind::LessEqual => Some(BinaryOperator::LessEqual),
        TokenKind::Greater => Some(BinaryOperator::Greater),
        TokenKind::GreaterEqual => Some(BinaryOperator::GreaterEqual),
        _ => None,
    }
}

fn additive_operator(kind: &TokenKind) -> Option<BinaryOperator> {
    match kind {
        TokenKind::Plus => Some(BinaryOperator::Add),
        TokenKind::Minus => Some(BinaryOperator::Subtract),
        _ => None,
    }
}

fn multiplicative_operator(kind: &TokenKind) -> Option<BinaryOperator> {
    match kind {
        TokenKind::Star => Some(BinaryOperator::Multiply),
        TokenKind::Slash => Some(BinaryOperator::Divide),
        TokenKind::Percent => Some(BinaryOperator::Remainder),
        _ => None,
    }
}
