use crate::diagnostic::Diagnostic;
use crate::syntax::ast;
use crate::syntax::token::{StringSegment, TokenKind};

use super::{ParseResult, Parser};

impl Parser<'_> {
    pub(super) fn parse_item(&mut self) -> ParseResult<ast::Item> {
        match self.peek().kind {
            TokenKind::From => self.parse_import().map(ast::Item::Import),
            TokenKind::Layer => self.parse_layer_declaration().map(ast::Item::Layer),
            TokenKind::Layers => self.parse_layers_declaration().map(ast::Item::Layers),
            TokenKind::Export => self.parse_export_declaration().map(ast::Item::Export),
            TokenKind::Type => {
                if self.type_starts_alias() {
                    self.parse_type_alias_declaration()
                        .map(ast::Item::TypeAlias)
                } else {
                    self.parse_type_declaration().map(ast::Item::Type)
                }
            }
            TokenKind::Effect => self.parse_effect_declaration().map(ast::Item::Effect),
            TokenKind::Fn => self.parse_function_declaration().map(ast::Item::Function),
            TokenKind::Handler => self.parse_handler_declaration().map(ast::Item::Handler),
            TokenKind::Handlers => self
                .parse_handler_group_declaration()
                .map(ast::Item::HandlerGroup),
            TokenKind::Machine => self.parse_machine_declaration().map(ast::Item::Machine),
            _ => Err(self.expected("a declaration")),
        }
    }

    pub(super) fn type_starts_alias(&self) -> bool {
        matches!(&self.peek_nth(1).kind, TokenKind::Identifier(name) if name == "alias")
    }

    pub(super) fn parse_import(&mut self) -> ParseResult<ast::Import> {
        let keyword = self.expect(TokenKind::From, "`from`")?;
        let path = self.parse_import_path()?;
        self.expect(TokenKind::Import, "`import`")?;
        self.expect(TokenKind::LeftBrace, "`{`")?;
        if self.at(TokenKind::RightBrace) {
            return Err(self.expected("an import name"));
        }
        let names = self.parse_comma_list(TokenKind::RightBrace, Parser::parse_import_name)?;
        self.expect(TokenKind::RightBrace, "`}`")?;
        let semicolon = self.expect_semicolon("declaration")?;
        Ok(ast::Import {
            path: path.0,
            path_span: path.1,
            names,
            span: keyword.span.to(semicolon.span),
        })
    }

    pub(super) fn parse_import_path(&mut self) -> ParseResult<(String, crate::span::Span)> {
        match self.peek().kind.clone() {
            TokenKind::String(segments) => {
                let span = self.advance().span;
                let mut path = String::new();
                for segment in segments {
                    match segment {
                        StringSegment::Literal(text) => path.push_str(&text),
                        StringSegment::Interpolation(_) => {
                            return Err(Diagnostic::new(
                                "an import path is a plain string without interpolation",
                                span,
                            ));
                        }
                    }
                }
                Ok((path, span))
            }
            _ => Err(self.expected("a quoted import path")),
        }
    }

    pub(super) fn parse_import_name(&mut self) -> ParseResult<ast::ImportName> {
        let name = self.expect_identifier("an import name")?;
        if self.accept(TokenKind::Dot).is_some() {
            let member = self.expect_identifier("an import name")?;
            return Err(Diagnostic::new(
                format!(
                    "import the type `{}`; its namespace comes with it",
                    name.name
                ),
                name.span.to(member.span),
            ));
        }
        let alias = if self.accept(TokenKind::As).is_some() {
            Some(self.expect_identifier("an import alias")?)
        } else {
            None
        };
        Ok(ast::ImportName { name, alias })
    }

    pub(super) fn parse_layer_declaration(&mut self) -> ParseResult<ast::LayerDeclaration> {
        let keyword = self.expect(TokenKind::Layer, "`layer`")?;
        let name = self.expect_identifier("a layer name")?;
        let semicolon = self.expect_semicolon("declaration")?;
        Ok(ast::LayerDeclaration {
            name,
            span: keyword.span.to(semicolon.span),
        })
    }

    pub(super) fn parse_layers_declaration(&mut self) -> ParseResult<ast::LayersDeclaration> {
        let keyword = self.expect(TokenKind::Layers, "`layers`")?;
        self.expect(TokenKind::LeftBracket, "`[`")?;
        if self.at(TokenKind::RightBracket) {
            return Err(self.expected("a layer name"));
        }
        let names = self.parse_comma_list(TokenKind::RightBracket, |parser| {
            parser.expect_identifier("a layer name")
        })?;
        self.expect(TokenKind::RightBracket, "`]`")?;
        let semicolon = self.expect_semicolon("declaration")?;
        Ok(ast::LayersDeclaration {
            names,
            span: keyword.span.to(semicolon.span),
        })
    }

    pub(super) fn parse_export_declaration(&mut self) -> ParseResult<ast::ExportDeclaration> {
        let keyword = self.expect(TokenKind::Export, "`export`")?;
        self.expect(TokenKind::LeftBrace, "`{`")?;
        if self.at(TokenKind::RightBrace) {
            return Err(self.expected("an export name"));
        }
        let names = self.parse_comma_list(TokenKind::RightBrace, Parser::parse_export_name)?;
        self.expect(TokenKind::RightBrace, "`}`")?;
        let semicolon = self.expect_semicolon("declaration")?;
        Ok(ast::ExportDeclaration {
            names,
            span: keyword.span.to(semicolon.span),
        })
    }

    pub(super) fn parse_export_name(&mut self) -> ParseResult<ast::QualifiedName> {
        let first = self.expect_identifier("an export name")?;
        if self.accept(TokenKind::Dot).is_some() {
            let name = self.expect_identifier("an export name")?;
            Ok(ast::QualifiedName {
                span: first.span.to(name.span),
                namespace: Some(first),
                name,
            })
        } else {
            Ok(ast::QualifiedName {
                span: first.span,
                namespace: None,
                name: first,
            })
        }
    }

    pub(super) fn parse_type_declaration(&mut self) -> ParseResult<ast::TypeDeclaration> {
        let keyword = self.expect(TokenKind::Type, "`type`")?;
        let name = self.expect_identifier("a type name")?;
        let type_parameters = if self.at(TokenKind::Less) {
            self.parse_type_parameters()?
        } else {
            Vec::new()
        };
        self.expect(TokenKind::Equals, "`=`")?;
        let definition = if self.at(TokenKind::LeftBrace) {
            ast::TypeDefinition::Record(self.parse_field_declarations()?)
        } else if self.at(TokenKind::Bar) {
            let mut variants = Vec::new();
            while self.at(TokenKind::Bar) {
                variants.push(self.parse_variant_declaration()?);
            }
            ast::TypeDefinition::Sum(variants)
        } else {
            ast::TypeDefinition::Brand(self.parse_type()?)
        };
        let semicolon = self.expect_semicolon("declaration")?;
        Ok(ast::TypeDeclaration {
            id: self.next_id(),
            name,
            type_parameters,
            definition,
            span: keyword.span.to(semicolon.span),
        })
    }

    pub(super) fn parse_variant_declaration(&mut self) -> ParseResult<ast::VariantDeclaration> {
        let bar = self.expect(TokenKind::Bar, "`|`")?;
        let name = self.expect_identifier("a variant name")?;
        let payload = if self.accept(TokenKind::LeftParenthesis).is_some() {
            let payload = self.parse_type()?;
            self.expect(TokenKind::RightParenthesis, "`)`")?;
            ast::VariantPayload::Positional(payload)
        } else if self.at(TokenKind::LeftBrace) {
            ast::VariantPayload::Fields(self.parse_field_declarations()?)
        } else {
            ast::VariantPayload::None
        };
        Ok(ast::VariantDeclaration {
            id: self.next_id(),
            name,
            payload,
            span: bar.span.to(self.previous_span()),
        })
    }

    pub(super) fn parse_type_alias_declaration(
        &mut self,
    ) -> ParseResult<ast::TypeAliasDeclaration> {
        let keyword = self.expect(TokenKind::Type, "`type`")?;
        self.expect_identifier("`alias`")?;
        let name = self.expect_identifier("an alias name")?;
        self.expect(TokenKind::Equals, "`=`")?;
        let target = if self.at(TokenKind::LeftBracket) {
            self.expect(TokenKind::LeftBracket, "`[`")?;
            if self.at(TokenKind::RightBracket) {
                return Err(self.expected("an effect name"));
            }
            let effects =
                self.parse_comma_list(TokenKind::RightBracket, Parser::parse_effect_reference)?;
            self.expect(TokenKind::RightBracket, "`]`")?;
            ast::AliasTarget::Effects(effects)
        } else if self.at(TokenKind::LeftParenthesis) {
            ast::AliasTarget::Function(self.parse_function_type()?)
        } else {
            return Err(self.expected("an effect list or a function type"));
        };
        let semicolon = self.expect_semicolon("declaration")?;
        let span = keyword.span.to(semicolon.span);
        Ok(ast::TypeAliasDeclaration {
            id: self.next_id(),
            name,
            target,
            span,
        })
    }

    pub(super) fn parse_effect_declaration(&mut self) -> ParseResult<ast::EffectDeclaration> {
        let keyword = self.expect(TokenKind::Effect, "`effect`")?;
        let name = self.expect_identifier("an effect name")?;
        let type_parameters = if self.at(TokenKind::Less) {
            self.parse_type_parameters()?
        } else {
            Vec::new()
        };
        self.expect(TokenKind::LeftBrace, "`{`")?;
        let mut operations = Vec::new();
        while !self.at(TokenKind::RightBrace) {
            operations.push(self.parse_operation_declaration()?);
        }
        let close = self.expect(TokenKind::RightBrace, "`}`")?;
        Ok(ast::EffectDeclaration {
            id: self.next_id(),
            name,
            type_parameters,
            operations,
            span: keyword.span.to(close.span),
        })
    }

    pub(super) fn parse_operation_declaration(&mut self) -> ParseResult<ast::OperationDeclaration> {
        let name = self.expect_identifier("an operation name")?;
        let type_parameters = if self.at(TokenKind::Less) {
            self.parse_type_parameters()?
        } else {
            Vec::new()
        };
        let parameters = self.parse_parameters()?;
        let needs = if self.at(TokenKind::Needs) {
            Some(self.parse_needs()?)
        } else {
            None
        };
        self.expect(TokenKind::Arrow, "`->`")?;
        let result = self.parse_type()?;
        let semicolon = self.expect_semicolon("declaration")?;
        let span = name.span.to(semicolon.span);
        Ok(ast::OperationDeclaration {
            id: self.next_id(),
            name,
            type_parameters,
            parameters,
            needs,
            result,
            span,
        })
    }

    pub(super) fn parse_parameters(&mut self) -> ParseResult<Vec<ast::Parameter>> {
        self.expect(TokenKind::LeftParenthesis, "`(`")?;
        let parameters =
            self.parse_comma_list(TokenKind::RightParenthesis, Parser::parse_parameter)?;
        self.expect(TokenKind::RightParenthesis, "`)`")?;
        Ok(parameters)
    }

    pub(super) fn parse_parameter(&mut self) -> ParseResult<ast::Parameter> {
        let pattern = self.parse_pattern()?;
        self.expect(TokenKind::Colon, "`:`")?;
        let parameter_type = self.parse_type()?;
        Ok(ast::Parameter {
            id: self.next_id(),
            span: pattern.span.to(parameter_type.span),
            pattern,
            parameter_type,
        })
    }

    pub(super) fn parse_declaration_name(
        &mut self,
        expected: &str,
    ) -> ParseResult<ast::QualifiedName> {
        let first = self.expect_identifier(expected)?;
        if self.accept(TokenKind::Dot).is_some() {
            let name = self.expect_identifier(expected)?;
            Ok(ast::QualifiedName {
                span: first.span.to(name.span),
                namespace: Some(first),
                name,
            })
        } else {
            Ok(ast::QualifiedName {
                span: first.span,
                namespace: None,
                name: first,
            })
        }
    }

    pub(super) fn parse_function_declaration(&mut self) -> ParseResult<ast::FunctionDeclaration> {
        let keyword = self.expect(TokenKind::Fn, "`fn`")?;
        let name = self.parse_declaration_name("a function name")?;
        let type_parameters = if self.at(TokenKind::Less) {
            self.parse_type_parameters()?
        } else {
            Vec::new()
        };
        let parameters = self.parse_parameters()?;
        let needs = if self.at(TokenKind::Needs) {
            Some(self.parse_needs()?)
        } else {
            None
        };
        self.expect(TokenKind::Arrow, "`->`")?;
        let result = self.parse_type()?;
        let body = if self.at(TokenKind::LeftBrace) {
            Some(self.parse_block()?)
        } else if self.accept(TokenKind::Semicolon).is_some() {
            None
        } else {
            return Err(self.expected("a block or `;`"));
        };
        let end = self.previous_span();
        Ok(ast::FunctionDeclaration {
            id: self.next_id(),
            name,
            type_parameters,
            parameters,
            needs,
            result,
            body,
            span: keyword.span.to(end),
        })
    }

    pub(super) fn parse_handler_declaration(&mut self) -> ParseResult<ast::HandlerDeclaration> {
        let keyword = self.expect(TokenKind::Handler, "`handler`")?;
        let name = self.expect_identifier("a handler name")?;
        let type_parameters = if self.at(TokenKind::Less) {
            self.parse_type_parameters()?
        } else {
            Vec::new()
        };
        let parameters = self.parse_parameters()?;
        let needs = if self.at(TokenKind::Needs) {
            Some(self.parse_needs()?)
        } else {
            None
        };
        self.expect(TokenKind::Arrow, "`->`")?;
        let effect = self.parse_effect_reference()?;
        let body = if self.at(TokenKind::LeftBrace) {
            Some(self.parse_handler_body()?)
        } else if self.accept(TokenKind::Semicolon).is_some() {
            None
        } else {
            return Err(self.expected("a block or `;`"));
        };
        let end = self.previous_span();
        Ok(ast::HandlerDeclaration {
            id: self.next_id(),
            name,
            type_parameters,
            parameters,
            needs,
            effect,
            body,
            span: keyword.span.to(end),
        })
    }

    pub(super) fn parse_handler_body(&mut self) -> ParseResult<ast::HandlerBody> {
        self.expect(TokenKind::LeftBrace, "`{`")?;
        let mut setup = Vec::new();
        let mut operations = Vec::new();
        let mut finally = None;
        while !self.at(TokenKind::RightBrace) {
            if self.at(TokenKind::Let) {
                if !operations.is_empty() || finally.is_some() {
                    return Err(handler_order_error(self));
                }
                setup.push(self.parse_let_statement()?);
            } else if self.at(TokenKind::Finally) {
                if finally.is_some() {
                    return Err(handler_order_error(self));
                }
                let keyword = self.advance();
                self.expect(TokenKind::LeftParenthesis, "`(`")?;
                self.expect(TokenKind::RightParenthesis, "`)`")?;
                let body = self.parse_block()?;
                finally = Some(ast::FinallyBlock {
                    id: self.next_id(),
                    span: keyword.span.to(body.span),
                    body,
                });
            } else {
                if finally.is_some() {
                    return Err(handler_order_error(self));
                }
                operations.push(self.parse_operation_implementation()?);
            }
        }
        self.expect(TokenKind::RightBrace, "`}`")?;
        Ok(ast::HandlerBody {
            setup,
            operations,
            finally,
        })
    }

    pub(super) fn parse_operation_implementation(
        &mut self,
    ) -> ParseResult<ast::OperationImplementation> {
        let name = self.expect_identifier("an operation name")?;
        self.expect(TokenKind::LeftParenthesis, "`(`")?;
        let parameters =
            self.parse_comma_list(TokenKind::RightParenthesis, Parser::parse_pattern)?;
        self.expect(TokenKind::RightParenthesis, "`)`")?;
        let body = self.parse_block()?;
        Ok(ast::OperationImplementation {
            id: self.next_id(),
            span: name.span.to(body.span),
            name,
            parameters,
            body,
        })
    }

    pub(super) fn parse_handler_group_declaration(
        &mut self,
    ) -> ParseResult<ast::HandlerGroupDeclaration> {
        let keyword = self.expect(TokenKind::Handlers, "`handlers`")?;
        let name = self.expect_identifier("a handler group name")?;
        let parameters = self.parse_parameters()?;
        self.expect(TokenKind::LeftBrace, "`{`")?;
        if self.at(TokenKind::RightBrace) {
            return Err(self.expected("a handler application"));
        }
        let handlers =
            self.parse_comma_list(TokenKind::RightBrace, Parser::parse_handler_application)?;
        let close = self.expect(TokenKind::RightBrace, "`}`")?;
        Ok(ast::HandlerGroupDeclaration {
            id: self.next_id(),
            name,
            parameters,
            handlers,
            span: keyword.span.to(close.span),
        })
    }

    pub(super) fn parse_machine_declaration(&mut self) -> ParseResult<ast::MachineDeclaration> {
        let keyword = self.expect(TokenKind::Machine, "`machine`")?;
        let name = self.expect_identifier("a machine name")?;
        let type_parameters = if self.at(TokenKind::Less) {
            self.parse_type_parameters()?
        } else {
            Vec::new()
        };
        let parameters = self.parse_parameters()?;
        let needs = if self.at(TokenKind::Needs) {
            Some(self.parse_needs()?)
        } else {
            None
        };
        self.expect(TokenKind::Arrow, "`->`")?;
        let machine = self.parse_effect_reference()?;
        self.expect(TokenKind::LeftBrace, "`{`")?;
        let mut operations = Vec::new();
        while !self.at(TokenKind::RightBrace) {
            operations.push(self.parse_machine_operation()?);
        }
        let close = self.expect(TokenKind::RightBrace, "`}`")?;
        if operations.len() != 2 {
            return Err(Diagnostic::new(
                "a machine has exactly two operations: initial() and transition(state, event)",
                close.span,
            ));
        }
        let mut operations = operations.into_iter();
        let initial = operations.next().expect("two operations");
        let transition = operations.next().expect("two operations");
        Ok(ast::MachineDeclaration {
            id: self.next_id(),
            name,
            type_parameters,
            parameters,
            needs,
            machine,
            initial,
            transition,
            span: keyword.span.to(close.span),
        })
    }

    pub(super) fn parse_machine_operation(&mut self) -> ParseResult<ast::MachineOperation> {
        let name = self.expect_identifier("a machine operation name")?;
        self.expect(TokenKind::LeftParenthesis, "`(`")?;
        let parameters =
            self.parse_comma_list(TokenKind::RightParenthesis, Parser::parse_pattern)?;
        self.expect(TokenKind::RightParenthesis, "`)`")?;
        let body = self.parse_block()?;
        Ok(ast::MachineOperation {
            id: self.next_id(),
            span: name.span.to(body.span),
            name,
            parameters,
            body,
        })
    }
}

fn handler_order_error(parser: &Parser<'_>) -> Diagnostic {
    Diagnostic::new(
        "a handler lists its `let` lines first, then its operations, then `finally`",
        parser.peek().span,
    )
}
