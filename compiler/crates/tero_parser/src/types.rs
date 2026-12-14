use tero_ast::{FieldDecl, Name, TypeBody, TypeDecl, TypeExpr, TypeExprKind, VariantDecl};
use tero_base::FileKind;
use tero_lexer::{Keyword, Punct, TokenKind};

use crate::parser::{PResult, Parser, Trailing};

impl<'a> Parser<'a> {
    pub(crate) fn type_expr(&mut self, kind: TypeExprKind, span: tero_base::Span) -> TypeExpr {
        TypeExpr {
            id: self.fresh(),
            kind,
            span,
        }
    }

    pub(crate) fn parse_type(&mut self) -> PResult<TypeExpr> {
        self.nested(|parser| parser.parse_type_form())
    }

    fn parse_type_form(&mut self) -> PResult<TypeExpr> {
        let token = self.peek();
        match &token.kind {
            TokenKind::Punct(Punct::LParen) => self.parse_function_type(),
            TokenKind::SnakeName(_) | TokenKind::PascalName(_) => self.parse_named_type(),
            TokenKind::Keyword(_) | TokenKind::Underscore => {
                let name = self.expect_name("a type", tero_rules::notation::GRAMMAR)?;
                Err(self.unexpected_type(name.span))
            }
            _ => Err(self.unexpected(tero_rules::notation::GRAMMAR, "a type")),
        }
    }

    fn unexpected_type(&mut self, span: tero_base::Span) -> crate::parser::Abort {
        self.error(
            tero_rules::notation::GRAMMAR,
            span,
            "expected a type".to_string(),
        )
    }

    fn parse_function_type(&mut self) -> PResult<TypeExpr> {
        let open = self.bump();
        let (params, _) = self.parse_list(Punct::RParen, Trailing::Forbidden, |parser| {
            parser.parse_type_plain()
        })?;
        self.expect_punct(
            Punct::FatArrow,
            tero_rules::types::function::FORM,
            "`=>` and the result type of a function type",
        )?;
        let result = self.parse_type()?;
        let span = self.span_from(open.span);
        Ok(self.type_expr(
            TypeExprKind::Function {
                params,
                result: Box::new(result),
            },
            span,
        ))
    }

    fn parse_named_type(&mut self) -> PResult<TypeExpr> {
        let token = self.bump();
        let name_text = match &token.kind {
            TokenKind::SnakeName(text) | TokenKind::PascalName(text) => text.clone(),
            _ => unreachable!("a named type starts with a name"),
        };
        let name = self.name_from(token, &name_text);
        if self.at_punct(Punct::Dot) {
            let dot = self.peek();
            return Err(self.error(
                tero_rules::types::sum::variant::NOTYPE,
                dot.span.to(self.nth(1).span),
                format!(
                    "`{name_text}` followed by a variant name is not a type: a variant isn't a type"
                ),
            ));
        }
        let args = if self.at_punct(Punct::Less) {
            let less = self.peek();
            if less.space_before {
                self.soft(
                    tero_rules::lexical::token::ANGLE,
                    less.span,
                    format!(
                        "the type arguments of `{name_text}` must follow the name with no space"
                    ),
                );
            }
            self.parse_type_args()?
        } else {
            Vec::new()
        };
        let span = self.span_from(token.span);
        Ok(self.type_expr(TypeExprKind::Named { name, args }, span))
    }

    pub(crate) fn parse_type_args(&mut self) -> PResult<Vec<TypeExpr>> {
        let open = self.bump();
        let (args, close) = self.parse_list(Punct::Greater, Trailing::Forbidden, |parser| {
            parser.parse_type_arg()
        })?;
        if args.is_empty() {
            return Err(self.error(
                tero_rules::notation::GRAMMAR,
                open.span.to(close.span),
                "type arguments are empty: write at least one type between `<` and `>`".to_string(),
            ));
        }
        Ok(args)
    }

    pub(crate) fn parse_type_arg(&mut self) -> PResult<TypeExpr> {
        let first = self.parse_type()?;
        if !self.at_punct(Punct::Bar) {
            return Ok(first);
        }
        let start = first.span;
        let mut members = vec![first];
        while self.eat_punct(Punct::Bar).is_some() {
            members.push(self.parse_type()?);
        }
        let span = self.span_from(start);
        Ok(self.type_expr(TypeExprKind::Union(members), span))
    }

    pub(crate) fn parse_type_plain(&mut self) -> PResult<TypeExpr> {
        let first = self.parse_type()?;
        if !self.at_punct(Punct::Bar) {
            return Ok(first);
        }
        let bar = self.peek();
        self.soft(
            tero_rules::failures::union::WHERE,
            bar.span,
            "a union of types appears only as the error type of a Result and in `catch<...>`"
                .to_string(),
        );
        while self.eat_punct(Punct::Bar).is_some() {
            self.parse_type()?;
        }
        Ok(first)
    }

    pub(crate) fn parse_type_params(&mut self) -> PResult<Vec<Name>> {
        let open = self.bump();
        let (params, close) = self.parse_list(Punct::Greater, Trailing::Forbidden, |parser| {
            parser.expect_name("a type parameter name", tero_rules::types::generic::PARAMS)
        })?;
        if params.is_empty() {
            return Err(self.error(
                tero_rules::types::generic::PARAMS,
                open.span.to(close.span),
                "type parameters are empty: write at least one name between `<` and `>`"
                    .to_string(),
            ));
        }
        Ok(params)
    }

    pub(crate) fn parse_field_decls(&mut self) -> PResult<Vec<FieldDecl>> {
        let (fields, _) = self.parse_list(Punct::RBrace, Trailing::Allowed, |parser| {
            parser.parse_field_decl()
        })?;
        Ok(fields)
    }

    fn parse_field_decl(&mut self) -> PResult<FieldDecl> {
        let name = self.expect_field_name("a field name", tero_rules::types::record::FIELDS)?;
        self.expect_punct(
            Punct::Colon,
            tero_rules::types::record::FIELDS,
            "`:` and the type of the field",
        )?;
        let ty = self.parse_type_plain()?;
        Ok(FieldDecl { name, ty })
    }

    pub(crate) fn parse_type_decl(&mut self) -> PResult<TypeDecl> {
        let start = self.peek().span;
        let opaque_token = self.eat_keyword(Keyword::Opaque);
        self.expect_keyword(
            Keyword::Type,
            tero_rules::types::opaque::FORM,
            "`type` after `opaque`",
        )?;
        let name = self.expect_name("a type name", tero_rules::types::decl::FORM)?;
        let params = if self.at_punct(Punct::Less) {
            self.parse_type_params()?
        } else {
            Vec::new()
        };
        if self.kind == FileKind::Library && self.eat_punct(Punct::Semicolon).is_some() {
            return Ok(TypeDecl {
                opaque: opaque_token.is_some(),
                name,
                params,
                body: None,
                span: self.span_from(start),
            });
        }
        self.expect_punct(
            Punct::Eq,
            tero_rules::types::decl::FORM,
            "`=` and the body of the type",
        )?;
        let body = self.parse_type_body(&name)?;
        if let (Some(opaque), TypeBody::Sum(_)) = (opaque_token, &body) {
            self.soft_undecided(
                tero_rules::types::opaque::SUM,
                opaque.span,
                "`opaque` on a sum type",
            );
        }
        self.expect_terminator(
            tero_rules::lexical::end::SEMICOLON_DECLARATION,
            &format!("the declaration of type `{}`", name.text),
        )?;
        Ok(TypeDecl {
            opaque: opaque_token.is_some(),
            name,
            params,
            body: Some(body),
            span: self.span_from(start),
        })
    }

    fn parse_type_body(&mut self, name: &Name) -> PResult<TypeBody> {
        let token = self.peek();
        match &token.kind {
            TokenKind::Punct(Punct::LBrace) => {
                self.bump();
                Ok(TypeBody::Record(self.parse_field_decls()?))
            }
            TokenKind::Punct(Punct::Bar) => Ok(TypeBody::Sum(self.parse_variants()?)),
            TokenKind::Keyword(Keyword::Brand) => {
                self.bump();
                Ok(TypeBody::Brand(self.parse_type_plain()?))
            }
            TokenKind::SnakeName(_)
            | TokenKind::PascalName(_)
            | TokenKind::Punct(Punct::LParen) => {
                let alias = self.parse_type()?;
                Err(self.error(
                    tero_rules::types::alias::NONE,
                    alias.span,
                    format!(
                        "the body of type `{}` is only another type: a type alias isn't allowed",
                        name.text
                    ),
                ))
            }
            _ => Err(self.unexpected(
                tero_rules::types::decl::FORM,
                "a record type, a sum type or `brand`",
            )),
        }
    }

    fn parse_variants(&mut self) -> PResult<Vec<VariantDecl>> {
        let mut variants = Vec::new();
        while let Some(bar) = self.eat_punct(Punct::Bar) {
            let name = self.expect_name("a variant name", tero_rules::types::sum::FORM)?;
            let fields = if self.at_punct(Punct::LBrace) {
                let open = self.bump();
                let fields = self.parse_field_decls()?;
                if fields.is_empty() {
                    self.soft_undecided(
                        tero_rules::types::sum::variant::EMPTY,
                        open.span.to(self.previous().span),
                        &format!("the variant `{}` with empty braces", name.text),
                    );
                }
                Some(fields)
            } else {
                None
            };
            variants.push(VariantDecl {
                name,
                fields,
                span: self.span_from(bar.span),
            });
        }
        Ok(variants)
    }
}
