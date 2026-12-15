use tero_ast::{
    ArrayRest, FieldPattern, FieldPatterns, Literal, Name, Pattern, PatternKind, RangeBound,
};
use tero_base::{Decimal, Span, StringLiteral, StringPart, decimal};
use tero_lexer::{Keyword, Punct, Token, TokenKind};

use crate::parser::{PResult, Parser, Trailing, keyword_rule};

enum FieldItem {
    Field(FieldPattern),
    Rest,
}

enum ArrayItem {
    Item(Pattern),
    Rest(Option<Name>, Span),
}

impl<'a> Parser<'a> {
    pub(crate) fn make_pattern(&mut self, kind: PatternKind, span: Span) -> Pattern {
        Pattern {
            id: self.fresh(),
            kind,
            span,
        }
    }

    pub(crate) fn parse_pattern(&mut self) -> PResult<Pattern> {
        let pattern = self.parse_alternatives()?;
        if self.eat_keyword(Keyword::As).is_none() {
            return Ok(pattern);
        }
        let name = self.expect_name("a name after `as`", tero_rules::matching::r#as::BINDS)?;
        self.check_binder(&name);
        let span = pattern.span.to(name.span);
        Ok(self.make_pattern(
            PatternKind::As {
                pattern: Box::new(pattern),
                name,
            },
            span,
        ))
    }

    fn parse_alternatives(&mut self) -> PResult<Pattern> {
        let first = self.parse_single_pattern()?;
        if !self.at_punct(Punct::Bar) {
            return Ok(first);
        }
        let start = first.span;
        let mut alternatives = vec![first];
        while self.eat_punct(Punct::Bar).is_some() {
            alternatives.push(self.parse_single_pattern()?);
        }
        let span = self.span_from(start);
        Ok(self.make_pattern(PatternKind::Or(alternatives), span))
    }

    fn parse_single_pattern(&mut self) -> PResult<Pattern> {
        self.nested(|parser| parser.parse_single_pattern_form())
    }

    fn parse_single_pattern_form(&mut self) -> PResult<Pattern> {
        let token = self.peek();
        match &token.kind {
            TokenKind::Underscore => {
                self.bump();
                Ok(self.make_pattern(PatternKind::Wildcard, token.span))
            }
            TokenKind::SnakeName(text) => {
                self.bump();
                let name = self.name_from(token, text);
                self.check_binder(&name);
                Ok(self.make_pattern(PatternKind::Bind(name), token.span))
            }
            TokenKind::Keyword(Keyword::True) => {
                self.bump();
                Ok(self.literal_pattern(Literal::Bool(true), false, token.span))
            }
            TokenKind::Keyword(Keyword::False) => {
                self.bump();
                Ok(self.literal_pattern(Literal::Bool(false), false, token.span))
            }
            TokenKind::String(literal) => {
                self.bump();
                if self.at_punct(Punct::DotDotEq) || self.at_punct(Punct::DotDot) {
                    return Err(self.error(
                        tero_rules::matching::range::TYPES,
                        token.span,
                        "a range pattern is for Int and Decimal values: a String is not a bound",
                    ));
                }
                Ok(self.string_pattern(literal, token.span))
            }
            TokenKind::Time(value) => {
                self.bump();
                Ok(self.literal_pattern(Literal::Time(value.clone()), false, token.span))
            }
            TokenKind::Int { .. } | TokenKind::Float { .. } | TokenKind::Decimal(_) => {
                self.parse_number_pattern(false, token)
            }
            TokenKind::Punct(Punct::Minus) => {
                self.bump();
                let number = self.peek();
                if !matches!(
                    number.kind,
                    TokenKind::Int { .. } | TokenKind::Float { .. } | TokenKind::Decimal(_)
                ) {
                    return Err(self.unexpected(
                        tero_rules::lexical::number::NEGATIVE,
                        "a number literal after `-` in a pattern",
                    ));
                }
                if number.space_before {
                    self.soft(
                        tero_rules::lexical::number::NEGATIVE,
                        token.span.to(number.span),
                        "in a pattern, `-` goes directly before the number, with no whitespace between them",
                    );
                }
                self.parse_number_pattern(true, token)
            }
            TokenKind::Punct(Punct::DotDotEq) => {
                self.bump();
                let (high, high_span) = self.parse_range_bound()?;
                Ok(self.make_pattern(
                    PatternKind::Range {
                        low: None,
                        high: Some(high),
                    },
                    token.span.to(high_span),
                ))
            }
            TokenKind::Punct(Punct::LParen) => {
                self.bump();
                let close = self.expect_punct(
                    Punct::RParen,
                    tero_rules::notation::GRAMMAR,
                    "`)`: the only pattern that starts with `(` is the unit `()`",
                )?;
                Ok(self.literal_pattern(Literal::Unit, false, token.span.to(close.span)))
            }
            TokenKind::Punct(Punct::LBracket) => self.parse_array_pattern(),
            TokenKind::PascalName(text) => self.parse_pascal_pattern(token, text),
            TokenKind::Keyword(keyword) => Err(self.error(
                keyword_rule(*keyword),
                token.span,
                format!("the keyword `{}` can't be used as a name", keyword.text()),
            )),
            _ => Err(self.unexpected(tero_rules::notation::GRAMMAR, "a pattern")),
        }
    }

    fn literal_pattern(&mut self, value: Literal, negative: bool, span: Span) -> Pattern {
        self.make_pattern(PatternKind::Literal { value, negative }, span)
    }

    fn string_pattern(&mut self, literal: &StringLiteral, span: Span) -> Pattern {
        let has_placeholder = literal
            .parts
            .iter()
            .any(|part| matches!(part, StringPart::Interpolation { .. }));
        if has_placeholder {
            let template = self.template_from(literal, span);
            self.make_pattern(PatternKind::Template(template), span)
        } else {
            let text = self.text_from(literal, span);
            self.literal_pattern(Literal::String(text), false, span)
        }
    }

    fn parse_number_pattern(&mut self, negative: bool, start: &Token) -> PResult<Pattern> {
        let token = self.bump();
        let range_follows = self.at_punct(Punct::DotDotEq) || self.at_punct(Punct::DotDot);
        match &token.kind {
            TokenKind::Int { magnitude } => {
                if !negative && *magnitude > i64::MAX as u64 {
                    self.soft(
                        tero_rules::lexical::number::RANGE,
                        token.span,
                        "this Int literal is outside the 64-bit signed range",
                    );
                }
                if range_follows {
                    let low = RangeBound::Int(signed_bound(negative, *magnitude));
                    return self.finish_range(low, start.span);
                }
                Ok(self.literal_pattern(
                    Literal::Int {
                        magnitude: *magnitude,
                    },
                    negative,
                    start.span.to(token.span),
                ))
            }
            TokenKind::Decimal(decimal) if range_follows => {
                let low = RangeBound::Decimal(signed_decimal(negative, *decimal));
                self.finish_range(low, start.span)
            }
            kind => {
                if range_follows {
                    return Err(self.error(
                        tero_rules::matching::range::TYPES,
                        start.span.to(token.span),
                        "a range pattern is for Int and Decimal values: a Float is not a bound",
                    ));
                }
                let value = match kind {
                    TokenKind::Float { value } => Literal::Float(*value),
                    TokenKind::Decimal(decimal) => Literal::Decimal(*decimal),
                    _ => unreachable!("a number pattern starts with a number"),
                };
                Ok(self.literal_pattern(value, negative, start.span.to(token.span)))
            }
        }
    }

    fn finish_range(&mut self, low: RangeBound, start: Span) -> PResult<Pattern> {
        if self.eat_punct(Punct::DotDot).is_some() {
            return Ok(self.make_pattern(
                PatternKind::Range {
                    low: Some(low),
                    high: None,
                },
                self.span_from(start),
            ));
        }
        self.bump();
        let (high, high_span) = self.parse_range_bound()?;
        if std::mem::discriminant(&low) != std::mem::discriminant(&high) {
            return Err(self.error(
                tero_rules::matching::range::TYPES,
                start.to(high_span),
                "both bounds of a range pattern are literals of one type",
            ));
        }
        Ok(self.make_pattern(
            PatternKind::Range {
                low: Some(low),
                high: Some(high),
            },
            self.span_from(start),
        ))
    }

    fn parse_range_bound(&mut self) -> PResult<(RangeBound, Span)> {
        let start = self.peek();
        let negative = self.eat_punct(Punct::Minus).is_some();
        let token = self.peek();
        let bound = match &token.kind {
            TokenKind::Int { magnitude } => {
                if !negative && *magnitude > i64::MAX as u64 {
                    self.soft(
                        tero_rules::lexical::number::RANGE,
                        token.span,
                        "this Int literal is outside the 64-bit signed range",
                    );
                }
                RangeBound::Int(signed_bound(negative, *magnitude))
            }
            TokenKind::Decimal(value) => RangeBound::Decimal(signed_decimal(negative, *value)),
            TokenKind::Float { .. } | TokenKind::String(_) => {
                return Err(self.error(
                    tero_rules::matching::range::TYPES,
                    token.span,
                    "a range pattern is for Int and Decimal values: this bound is not one",
                ));
            }
            _ => {
                return Err(self.unexpected(
                    tero_rules::notation::GRAMMAR,
                    "an Int or Decimal literal as the bound of a range",
                ));
            }
        };
        self.bump();
        if negative && token.space_before {
            self.soft(
                tero_rules::lexical::number::NEGATIVE,
                start.span.to(token.span),
                "in a pattern, `-` goes directly before the number, with no whitespace between them",
            );
        }
        Ok((bound, start.span.to(token.span)))
    }

    fn parse_pascal_pattern(&mut self, token: &'a Token, text: &str) -> PResult<Pattern> {
        self.bump();
        let type_name = self.name_from(token, text);
        if self.at_punct(Punct::Dot) {
            self.bump();
            let variant_token = self.peek();
            let TokenKind::PascalName(variant_text) = &variant_token.kind else {
                return Err(self.unexpected(
                    tero_rules::notation::GRAMMAR,
                    "a variant name after `.` in a pattern",
                ));
            };
            self.bump();
            let variant = self.name_from(variant_token, variant_text);
            let fields = if self.at_punct(Punct::LBrace) {
                Some(self.parse_field_patterns()?)
            } else {
                None
            };
            let span = self.span_from(token.span);
            return Ok(self.make_pattern(
                PatternKind::Variant {
                    type_name,
                    variant,
                    fields,
                },
                span,
            ));
        }
        if self.at_punct(Punct::LBrace) {
            let fields = self.parse_field_patterns()?;
            let span = self.span_from(token.span);
            return Ok(self.make_pattern(PatternKind::Record { type_name, fields }, span));
        }
        Ok(self.make_pattern(PatternKind::Type(type_name), token.span))
    }

    fn parse_field_patterns(&mut self) -> PResult<FieldPatterns> {
        self.bump();
        let (items, _) = self.parse_list(Punct::RBrace, Trailing::Allowed, |parser| {
            if parser.eat_punct(Punct::Ellipsis).is_some() {
                return Ok(FieldItem::Rest);
            }
            let name =
                parser.expect_field_name("a field name", tero_rules::matching::record::FIELDS)?;
            let pattern = if parser.eat_punct(Punct::Colon).is_some() {
                Some(parser.parse_pattern()?)
            } else {
                parser.check_binder(&name);
                None
            };
            Ok(FieldItem::Field(FieldPattern { name, pattern }))
        })?;
        let mut fields = Vec::new();
        let mut rest = false;
        for item in items {
            match item {
                FieldItem::Field(field) => {
                    if rest {
                        return Err(self.error(
                            tero_rules::matching::record::FIELDS,
                            field.name.span,
                            "`...` comes last in a record pattern".to_string(),
                        ));
                    }
                    fields.push(field);
                }
                FieldItem::Rest => rest = true,
            }
        }
        Ok(FieldPatterns { fields, rest })
    }

    fn parse_array_pattern(&mut self) -> PResult<Pattern> {
        let open = self.bump();
        let (parsed, _) = self.parse_list(Punct::RBracket, Trailing::Allowed, |parser| {
            if let Some(ellipsis) = parser.eat_punct(Punct::Ellipsis) {
                let named = matches!(parser.peek().kind, TokenKind::SnakeName(_));
                let rest = if named {
                    let name = parser.expect_name(
                        "a name for the rest of the array",
                        tero_rules::matching::array::FORMS,
                    )?;
                    parser.check_binder(&name);
                    Some(name)
                } else {
                    None
                };
                return Ok(ArrayItem::Rest(rest, ellipsis.span));
            }
            Ok(ArrayItem::Item(parser.parse_pattern()?))
        })?;
        let count = parsed.len();
        let mut items = Vec::new();
        let mut rest = None;
        for (index, item) in parsed.into_iter().enumerate() {
            match item {
                ArrayItem::Item(pattern) => {
                    if rest.is_some() {
                        return Err(self.error_undecided(
                            tero_rules::matching::array::REST_POSITION,
                            pattern.span,
                            "an item after the `...` rest of an array pattern",
                        ));
                    }
                    items.push(pattern);
                }
                ArrayItem::Rest(name, span) => {
                    let Some(name) = name else {
                        return Err(self.error_undecided(
                            tero_rules::matching::array::REST_POSITION,
                            span,
                            "`...` without a name in an array pattern",
                        ));
                    };
                    if index + 1 != count {
                        return Err(self.error_undecided(
                            tero_rules::matching::array::REST_POSITION,
                            span,
                            "`...` that is not last in an array pattern",
                        ));
                    }
                    rest = Some(ArrayRest {
                        position: items.len(),
                        span: span.to(name.span),
                        name: Some(name),
                    });
                }
            }
        }
        let span = self.span_from(open.span);
        Ok(self.make_pattern(PatternKind::Array { items, rest }, span))
    }
}

fn signed_decimal(negative: bool, value: Decimal) -> Decimal {
    if negative {
        decimal::negate(value)
    } else {
        value
    }
}

fn signed_bound(negative: bool, magnitude: u64) -> i128 {
    if negative {
        -(magnitude as i128)
    } else {
        magnitude as i128
    }
}
