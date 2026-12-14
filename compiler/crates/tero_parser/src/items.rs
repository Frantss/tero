use tero_ast::{
    ConstantDecl, FileAst, FunctionDecl, Import, ImportItem, Item, Name, SignatureLines,
};
use tero_base::{FileId, FileKind, Span, StringPart};
use tero_lexer::{Keyword, Punct, TokenKind};

use crate::parser::{PResult, Parser, Trailing};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemEnd {
    Block,
    Test,
    Other,
}

impl<'a> Parser<'a> {
    pub(crate) fn parse_file(&mut self, file: FileId) -> FileAst {
        let mut imports = Vec::new();
        let mut items = Vec::new();
        let mut seen_declaration = false;
        let mut last_end = ItemEnd::Other;
        loop {
            if self.at_eof() {
                break;
            }
            let start = self.pos;
            self.unit_diagnostics = self.diagnostics.len();
            if self.at_keyword(Keyword::From) {
                match self.parse_import() {
                    Ok(import) => {
                        if seen_declaration {
                            self.soft(
                                tero_rules::modules::import::TOP,
                                import.span,
                                "an import comes before every other declaration of the file",
                            );
                        }
                        imports.push(import);
                    }
                    Err(_) => self.recover_unit(start, false),
                }
                last_end = ItemEnd::Other;
                continue;
            }
            if self.at_punct(Punct::Semicolon) {
                self.report_stray_semicolon(last_end);
                self.bump();
                last_end = ItemEnd::Other;
                continue;
            }
            match self.parse_item() {
                Ok(item) => {
                    seen_declaration = true;
                    last_end = match &item {
                        Item::Test(_) | Item::Suite(_) => ItemEnd::Test,
                        Item::Function(_)
                        | Item::Effect(_)
                        | Item::Handler(_)
                        | Item::HandlerGroup(_)
                        | Item::Machine(_) => ItemEnd::Block,
                        Item::Type(_) | Item::Constant(_) => ItemEnd::Other,
                    };
                    items.push(item);
                }
                Err(_) => {
                    seen_declaration = true;
                    last_end = ItemEnd::Other;
                    self.recover_item(start);
                }
            }
        }
        FileAst {
            file,
            imports,
            items,
        }
    }

    fn report_stray_semicolon(&mut self, last_end: ItemEnd) {
        let span = self.peek().span;
        match last_end {
            ItemEnd::Block => self.soft(
                tero_rules::lexical::end::BLOCK_DECLARATION,
                span,
                "a declaration that ends at its closing `}` has no `;` after it",
            ),
            ItemEnd::Test => self.soft(
                tero_rules::lexical::end::TEST_DECLARATION,
                span,
                "a test or suite declaration ends at its closing `}`, with no `;`",
            ),
            ItemEnd::Other => self.soft(
                tero_rules::notation::GRAMMAR,
                span,
                "a `;` can't stand here: expected a declaration",
            ),
        }
    }

    fn starts_item(&self, index: usize) -> bool {
        matches!(
            self.token_at(index).kind,
            TokenKind::Keyword(
                Keyword::Fn
                    | Keyword::Type
                    | Keyword::Opaque
                    | Keyword::Let
                    | Keyword::Effect
                    | Keyword::Handler
                    | Keyword::Machine
                    | Keyword::Needs
                    | Keyword::Fails
                    | Keyword::From
                    | Keyword::Test
                    | Keyword::Integration
                    | Keyword::Suite
            )
        )
    }

    fn recover_item(&mut self, start: usize) {
        if self.pos > start && self.starts_on_new_line() && self.starts_item(self.pos) {
            return;
        }
        if !self.starts_item(start) {
            self.pos = self.pos.max(start);
            if self.pos == start {
                self.bump();
            }
            while !self.at_eof() && !self.starts_item(self.pos) {
                self.pos += 1;
            }
            return;
        }
        let ends_at_brace = !matches!(
            self.token_at(start).kind,
            TokenKind::Keyword(Keyword::Type | Keyword::Opaque | Keyword::Let | Keyword::From)
        );
        self.recover_unit(start, ends_at_brace);
    }

    fn parse_import(&mut self) -> PResult<Import> {
        let start = self.bump();
        let token = self.peek();
        let TokenKind::String(literal) = &token.kind else {
            return Err(self.unexpected(
                tero_rules::modules::path::STRING,
                "the module path as a string",
            ));
        };
        self.bump();
        let mut path = String::new();
        for part in &literal.parts {
            match part {
                StringPart::Text(text) => path.push_str(text),
                StringPart::Interpolation { .. } => {
                    self.soft(
                        tero_rules::modules::path::PLAIN,
                        token.span,
                        "a module path has no interpolation and no escape",
                    );
                    break;
                }
            }
        }
        self.expect_keyword(
            Keyword::Import,
            tero_rules::notation::GRAMMAR,
            "`import` after the module path",
        )?;
        if self.at_punct(Punct::Star) {
            let span = self.peek().span;
            return Err(self.error(
                tero_rules::modules::import::BY_NAME,
                span,
                "every name used from another module is imported by name: there are no wildcard imports",
            ));
        }
        let open = self.expect_punct(
            Punct::LBrace,
            tero_rules::notation::GRAMMAR,
            "`{` and the names to import",
        )?;
        let (items, _) = self.parse_list(Punct::RBrace, Trailing::Allowed, |parser| {
            parser.parse_import_item()
        })?;
        if items.is_empty() {
            return Err(self.error(
                tero_rules::notation::GRAMMAR,
                open.span.to(self.previous().span),
                "an import names at least one item".to_string(),
            ));
        }
        self.expect_terminator(
            tero_rules::lexical::end::SEMICOLON_DECLARATION,
            "the import",
        )?;
        Ok(Import {
            path,
            path_span: token.span,
            items,
            span: self.span_from(start.span),
        })
    }

    fn parse_import_item(&mut self) -> PResult<ImportItem> {
        let name = self.expect_name("a name to import", tero_rules::notation::GRAMMAR)?;
        if self.at_punct(Punct::Dot) {
            let span = self.peek().span;
            return Err(self.error(
                tero_rules::modules::import::MEMBER,
                name.span.to(span),
                format!(
                    "`{}` followed by a member can't be imported on its own: import the type",
                    name.text
                ),
            ));
        }
        let alias = if self.eat_keyword(Keyword::As).is_some() {
            Some(self.expect_name("a name after `as`", tero_rules::notation::GRAMMAR)?)
        } else {
            None
        };
        Ok(ImportItem { name, alias })
    }

    fn parse_item(&mut self) -> PResult<Item> {
        let start = self.peek().span;
        let lines = self.parse_signature_lines()?;
        let has_lines = lines.needs.is_some() || lines.fails.is_some();
        let token = self.peek();
        match &token.kind {
            TokenKind::Keyword(Keyword::Fn) => self.parse_function_decl(lines, start),
            TokenKind::Keyword(Keyword::Handler) => self.parse_handler_decl(lines, start),
            TokenKind::Keyword(Keyword::Machine) => self.parse_machine_decl(lines, start),
            TokenKind::Keyword(Keyword::Effect) => self.parse_effect_decl(lines, start),
            TokenKind::Keyword(Keyword::Suite) => self.parse_suite_decl(lines, start),
            _ if has_lines => Err(self.unexpected(
                tero_rules::functions::declaration::FORM,
                "a function, handler, machine or suite after the `needs` and `fails` lines",
            )),
            TokenKind::Keyword(Keyword::Type | Keyword::Opaque) => {
                Ok(Item::Type(self.parse_type_decl()?))
            }
            TokenKind::Keyword(Keyword::Let) => Ok(Item::Constant(self.parse_constant_decl()?)),
            TokenKind::Keyword(Keyword::Test | Keyword::Integration) => self.parse_test_decl(start),
            TokenKind::SnakeName(text)
                if matches!(text.as_str(), "test" | "integration" | "suite")
                    && self.kind != FileKind::Test =>
            {
                Err(self.error(
                    tero_rules::host::test::FORM,
                    token.span,
                    format!("`{text}` declarations appear only in test files, whose names end in `_test.tero`"),
                ))
            }
            TokenKind::Keyword(keyword) => Err(self.error(
                tero_rules::notation::GRAMMAR,
                token.span,
                format!(
                    "expected a declaration, found the keyword `{}`",
                    keyword.text()
                ),
            )),
            _ => Err(self.unexpected(tero_rules::notation::GRAMMAR, "a declaration")),
        }
    }

    fn parse_constant_decl(&mut self) -> PResult<ConstantDecl> {
        let start = self.bump();
        let name = self.expect_name("a constant name", tero_rules::bindings::constant::FORM)?;
        if self.at_punct(Punct::Colon) {
            let span = self.peek().span;
            return Err(self.error(
                tero_rules::bindings::r#let::NOTYPE,
                span,
                "a `let` has no type annotation: the type comes from the value",
            ));
        }
        self.expect_punct(
            Punct::Eq,
            tero_rules::bindings::constant::FORM,
            "`=` and the value of the constant",
        )?;
        let value = self.parse_constant_value()?;
        self.expect_terminator(
            tero_rules::lexical::end::SEMICOLON,
            &format!("the constant `{}`", name.text),
        )?;
        Ok(ConstantDecl {
            name,
            value,
            span: self.span_from(start.span),
        })
    }

    fn parse_function_name_part(&mut self) -> PResult<Name> {
        let token = self.peek();
        if let TokenKind::Keyword(keyword @ (Keyword::Project | Keyword::Module)) = &token.kind {
            self.bump();
            return Ok(self.name_from(token, keyword.text()));
        }
        self.expect_name("a function name", tero_rules::functions::declaration::FORM)
    }

    fn parse_function_decl(&mut self, lines: SignatureLines, start: Span) -> PResult<Item> {
        self.bump();
        let first = self.parse_function_name_part()?;
        let (namespace, name) = if self.eat_punct(Punct::Dot).is_some() {
            let token = self.peek();
            let member = match &token.kind {
                TokenKind::Keyword(keyword) => {
                    self.bump();
                    self.name_from(token, keyword.text())
                }
                _ => self.expect_name(
                    "a function name after the namespace",
                    tero_rules::functions::declaration::FORM,
                )?,
            };
            (Some(first), member)
        } else {
            (None, first)
        };
        let type_params = if self.at_punct(Punct::Less) {
            self.parse_type_params()?
        } else {
            Vec::new()
        };
        self.expect_punct(
            Punct::LParen,
            tero_rules::functions::declaration::FORM,
            "`(` and the parameters of the function",
        )?;
        let params = self.parse_params(tero_rules::functions::declaration::ANNOTATED)?;
        if !self.at_punct(Punct::Arrow) {
            return Err(self.unexpected(
                tero_rules::functions::declaration::ANNOTATED,
                "`->` and the return type: a signature is fully annotated, `-> Unit` included",
            ));
        }
        self.bump();
        let result = self.parse_type_plain()?;
        let body = if self.at_punct(Punct::LBrace) {
            Some(self.parse_block()?)
        } else if self.kind == FileKind::Library && self.eat_punct(Punct::Semicolon).is_some() {
            None
        } else {
            return Err(self.unexpected(
                tero_rules::functions::declaration::FORM,
                "a block with the body of the function",
            ));
        };
        Ok(Item::Function(FunctionDecl {
            lines,
            namespace,
            name,
            type_params,
            params,
            result,
            body,
            span: self.span_from(start),
        }))
    }
}
