use super::{ParseResult, Parser, plain_text};
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::syntax::ast::{
    Binder, Declaration, EffectDeclaration, FieldDeclaration, FunctionDeclaration,
    HandlerDeclaration, Import, OperationDeclaration, OperationHandler, Parameter, Program,
    TypeDeclaration, TypeDefinition, VariantDeclaration,
};
use crate::syntax::token::TokenKind;

impl Parser {
    pub(super) fn parse_program(&mut self, file: &str) -> ParseResult<Program> {
        let mut imports = Vec::new();
        while self.check(&TokenKind::From) {
            imports.push(self.parse_import()?);
        }
        let mut declarations = Vec::new();
        while !self.check(&TokenKind::EndOfFile) {
            declarations.push(self.parse_declaration()?);
        }
        Ok(Program {
            file: file.to_string(),
            imports,
            declarations,
        })
    }

    fn parse_import(&mut self) -> ParseResult<Import> {
        let start = self.advance().span;
        let library_token = self.current().clone();
        let TokenKind::Text(segments) = library_token.kind else {
            return Err(self.unexpected("a library name in quotes"));
        };
        let library = plain_text(&segments)
            .ok_or_else(|| Diagnostic::new("a library name is plain text", library_token.span))?;
        self.advance();
        self.expect(TokenKind::Import)?;
        self.expect(TokenKind::LeftBrace)?;
        let names = self.parse_separated(TokenKind::RightBrace, |parser| {
            parser.expect_identifier("an imported name")
        })?;
        Ok(Import {
            library,
            library_span: library_token.span,
            names,
            span: self.span_from(start),
        })
    }

    fn parse_declaration(&mut self) -> ParseResult<Declaration> {
        match self.kind() {
            TokenKind::Type => self.parse_type_declaration().map(Declaration::Type),
            TokenKind::Effect => self.parse_effect_declaration().map(Declaration::Effect),
            TokenKind::Handler => self.parse_handler_declaration().map(Declaration::Handler),
            TokenKind::Fn => self.parse_function_declaration().map(Declaration::Function),
            TokenKind::From => {
                Err(self.unexpected("a declaration; imports come before all declarations"))
            }
            _ => Err(self.unexpected("`type`, `effect`, `handler` or `fn`")),
        }
    }

    fn parse_type_declaration(&mut self) -> ParseResult<TypeDeclaration> {
        let start = self.advance().span;
        let name = self.expect_identifier("a type name")?;
        self.expect(TokenKind::Equals)?;
        let definition = if self.check(&TokenKind::Bar) {
            TypeDefinition::Sum(self.parse_variants()?)
        } else if self.check(&TokenKind::LeftBrace) {
            TypeDefinition::Record(self.parse_record_fields()?)
        } else {
            return Err(self.unexpected("`{` to start a record or `|` to start a variant"));
        };
        Ok(TypeDeclaration {
            name,
            definition,
            span: self.span_from(start),
        })
    }

    fn parse_variants(&mut self) -> ParseResult<Vec<VariantDeclaration>> {
        let mut variants = Vec::new();
        while self.check(&TokenKind::Bar) {
            let start = self.advance().span;
            let name = self.expect_identifier("a variant name")?;
            let fields = if self.check(&TokenKind::LeftBrace) {
                self.parse_record_fields()?
            } else {
                Vec::new()
            };
            variants.push(VariantDeclaration {
                name,
                fields,
                span: self.span_from(start),
            });
        }
        Ok(variants)
    }

    fn parse_record_fields(&mut self) -> ParseResult<Vec<FieldDeclaration>> {
        let open = self.expect(TokenKind::LeftBrace)?.span;
        let fields =
            self.parse_separated(TokenKind::RightBrace, Parser::parse_field_declaration)?;
        if fields.is_empty() {
            return Err(Diagnostic::new(
                "a record needs at least one field; write a variant without a payload as `| Name`",
                self.span_from(open),
            ));
        }
        Ok(fields)
    }

    fn parse_field_declaration(&mut self) -> ParseResult<FieldDeclaration> {
        let name = self.expect_identifier("a field name")?;
        self.expect(TokenKind::Colon)?;
        let field_type = self.parse_type()?;
        let span = self.span_from(name.span);
        Ok(FieldDeclaration {
            name,
            field_type,
            span,
        })
    }

    fn parse_effect_declaration(&mut self) -> ParseResult<EffectDeclaration> {
        let start = self.advance().span;
        let name = self.expect_identifier("an effect name")?;
        self.expect(TokenKind::LeftBrace)?;
        let mut operations = Vec::new();
        while !self.check(&TokenKind::RightBrace) {
            operations.push(self.parse_operation_declaration()?);
            self.expect_line_end()?;
        }
        self.expect(TokenKind::RightBrace)?;
        Ok(EffectDeclaration {
            name,
            operations,
            span: self.span_from(start),
        })
    }

    fn parse_operation_declaration(&mut self) -> ParseResult<OperationDeclaration> {
        let name = self.expect_identifier("an operation name")?;
        let parameters = self.parse_parameters()?;
        self.expect_described(TokenKind::Arrow, "`->` and a return type")?;
        let return_type = self.parse_type()?;
        let span = self.span_from(name.span);
        Ok(OperationDeclaration {
            name,
            parameters,
            return_type,
            span,
        })
    }

    fn parse_handler_declaration(&mut self) -> ParseResult<HandlerDeclaration> {
        let start = self.advance().span;
        let name = self.expect_identifier("a handler name")?;
        let parameters = self.parse_parameters()?;
        let needs = self.parse_needs("a handler")?;
        self.expect_described(TokenKind::Arrow, "`->` and the effect this handler handles")?;
        let effect = self.parse_effect_reference()?;
        self.expect(TokenKind::LeftBrace)?;
        let mut operations = Vec::new();
        while !self.check(&TokenKind::RightBrace) {
            operations.push(self.parse_operation_handler()?);
            self.expect_line_end()?;
        }
        self.expect(TokenKind::RightBrace)?;
        Ok(HandlerDeclaration {
            name,
            parameters,
            needs,
            effect,
            operations,
            span: self.span_from(start),
        })
    }

    fn parse_operation_handler(&mut self) -> ParseResult<OperationHandler> {
        let name = self.expect_identifier("an operation name")?;
        self.expect(TokenKind::LeftParenthesis)?;
        let parameters = self.parse_separated(TokenKind::RightParenthesis, |parser| {
            let name = parser.expect_identifier("a parameter name")?;
            Ok(Binder {
                id: parser.fresh_id(),
                name,
            })
        })?;
        let body = self.parse_block()?;
        let span = self.span_from(name.span);
        Ok(OperationHandler {
            name,
            parameters,
            body,
            span,
        })
    }

    fn parse_function_declaration(&mut self) -> ParseResult<FunctionDeclaration> {
        let start = self.advance().span;
        let name = self.expect_identifier("a function name")?;
        let parameters = self.parse_parameters()?;
        let needs = self.parse_needs("a function")?;
        self.expect_described(TokenKind::Arrow, "`->` and a return type")?;
        let return_type = self.parse_type()?;
        let body = self.parse_block()?;
        Ok(FunctionDeclaration {
            name,
            parameters,
            needs,
            return_type,
            body,
            span: self.span_from(start),
        })
    }

    fn parse_parameters(&mut self) -> ParseResult<Vec<Parameter>> {
        self.expect(TokenKind::LeftParenthesis)?;
        self.parse_separated(TokenKind::RightParenthesis, Parser::parse_parameter)
    }

    fn parse_parameter(&mut self) -> ParseResult<Parameter> {
        let name = self.expect_identifier("a parameter name")?;
        self.expect(TokenKind::Colon)?;
        let parameter_type = self.parse_type()?;
        let span = Span::new(name.span.start, self.previous_end());
        Ok(Parameter {
            id: self.fresh_id(),
            name,
            parameter_type,
            span,
        })
    }
}
