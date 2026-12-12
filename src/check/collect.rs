use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::syntax::ast::{
    Declaration, EffectDeclaration, EffectReference, FieldDeclaration, FunctionDeclaration,
    HandlerDeclaration, Identifier, Import, Parameter, Program, TypeDeclaration, TypeDefinition,
};

use super::declarations::{
    BUILTIN_TYPE_NAMES, ConstructorDefinition, Declarations, FAIL, FAIL_TO_RESULT,
    FunctionSignature, HandlerSignature, OperationSignature, TERMINAL_HANDLER, TERMINAL_LIBRARY,
    TypeKind,
};
use super::naming::{Case, violation};
use super::types::{ConstructorInfo, EffectKey, Type};

pub fn collect(program: &Program, diagnostics: &mut Vec<Diagnostic>) -> Declarations {
    let mut collector = Collector {
        diagnostics,
        declarations: Declarations::with_builtins(),
    };
    collector.collect_imports(&program.imports);
    collector.collect_type_names(program);
    collector.collect_constructors(program);
    collector.collect_effects(program);
    collector.collect_signatures(program);
    collector.check_main(program);
    collector.declarations
}

struct Collector<'a> {
    diagnostics: &'a mut Vec<Diagnostic>,
    declarations: Declarations,
}

impl Collector<'_> {
    fn error(&mut self, message: String, span: Span) {
        self.diagnostics.push(Diagnostic::new(message, span));
    }

    fn check_case(&mut self, kind: &str, identifier: &Identifier, case: Case) {
        if let Some(message) = violation(kind, &identifier.name, case) {
            self.error(message, identifier.span);
        }
    }

    fn declared_twice(&mut self, identifier: &Identifier) {
        self.error(
            format!("`{}` is declared twice", identifier.name),
            identifier.span,
        );
    }

    fn collect_imports(&mut self, imports: &[Import]) {
        for import in imports {
            if import.library != TERMINAL_LIBRARY {
                self.error(
                    format!("unknown library `{}`", import.library),
                    import.library_span,
                );
                continue;
            }
            for name in &import.names {
                if name.name == TERMINAL_HANDLER {
                    self.declarations
                        .imported_handlers
                        .insert(name.name.clone());
                } else {
                    self.error(
                        format!("library `{}` has no `{}`", import.library, name.name),
                        name.span,
                    );
                }
            }
        }
    }

    fn collect_type_names(&mut self, program: &Program) {
        for declaration in &program.declarations {
            let Declaration::Type(type_declaration) = declaration else {
                continue;
            };
            let name = &type_declaration.name;
            self.check_case("type", name, Case::Pascal);
            if BUILTIN_TYPE_NAMES.contains(&name.name.as_str())
                || self.declarations.types.contains_key(&name.name)
            {
                self.declared_twice(name);
                continue;
            }
            let kind = match &type_declaration.definition {
                TypeDefinition::Record(_) => TypeKind::Record,
                TypeDefinition::Sum(variants) => TypeKind::Sum(
                    variants
                        .iter()
                        .map(|variant| variant.name.name.clone())
                        .collect(),
                ),
            };
            self.declarations.types.insert(name.name.clone(), kind);
        }
    }

    fn collect_constructors(&mut self, program: &Program) {
        for declaration in &program.declarations {
            let Declaration::Type(type_declaration) = declaration else {
                continue;
            };
            self.collect_type_constructors(type_declaration);
        }
    }

    fn collect_type_constructors(&mut self, declaration: &TypeDeclaration) {
        let type_name = &declaration.name.name;
        match &declaration.definition {
            TypeDefinition::Record(fields) => {
                self.collect_constructor(&declaration.name, type_name, None, fields);
            }
            TypeDefinition::Sum(variants) => {
                for variant in variants {
                    self.check_case("variant", &variant.name, Case::Pascal);
                    self.collect_constructor(
                        &variant.name,
                        type_name,
                        Some(variant.name.name.clone()),
                        &variant.fields,
                    );
                }
            }
        }
    }

    fn collect_constructor(
        &mut self,
        name: &Identifier,
        type_name: &str,
        tag: Option<String>,
        fields: &[FieldDeclaration],
    ) {
        if self.declarations.constructors.contains_key(&name.name) {
            self.declared_twice(name);
            return;
        }
        let mut field_names: Vec<String> = Vec::new();
        let mut field_types = Vec::new();
        for field in fields {
            self.check_case("field", &field.name, Case::Snake);
            if field_names.contains(&field.name.name) {
                self.declared_twice(&field.name);
                continue;
            }
            field_names.push(field.name.name.clone());
            field_types.push(
                self.declarations
                    .resolve_type(&field.field_type, self.diagnostics),
            );
        }
        self.declarations.constructors.insert(
            name.name.clone(),
            ConstructorDefinition {
                info: ConstructorInfo {
                    type_name: type_name.to_string(),
                    tag,
                    fields: field_names,
                },
                field_types,
            },
        );
    }

    fn collect_effects(&mut self, program: &Program) {
        for declaration in &program.declarations {
            if let Declaration::Effect(effect) = declaration {
                self.collect_effect(effect);
            }
        }
    }

    fn collect_effect(&mut self, effect: &EffectDeclaration) {
        self.check_case("effect", &effect.name, Case::Pascal);
        if effect.name.name == FAIL || self.declarations.effects.contains_key(&effect.name.name) {
            self.declared_twice(&effect.name);
            return;
        }
        let mut operations: Vec<OperationSignature> = Vec::new();
        for operation in &effect.operations {
            self.check_case("operation", &operation.name, Case::Snake);
            if operations
                .iter()
                .any(|existing| existing.name == operation.name.name)
            {
                self.declared_twice(&operation.name);
                continue;
            }
            let mut parameters = Vec::new();
            for parameter in &operation.parameters {
                self.check_case("parameter", &parameter.name, Case::Snake);
                parameters.push(
                    self.declarations
                        .resolve_type(&parameter.parameter_type, self.diagnostics),
                );
            }
            let return_type = self
                .declarations
                .resolve_type(&operation.return_type, self.diagnostics);
            operations.push(OperationSignature {
                name: operation.name.name.clone(),
                parameters,
                return_type,
            });
        }
        self.declarations
            .effects
            .insert(effect.name.name.clone(), operations);
    }

    fn collect_signatures(&mut self, program: &Program) {
        for declaration in &program.declarations {
            match declaration {
                Declaration::Function(function) => self.collect_function(function),
                Declaration::Handler(handler) => self.collect_handler(handler),
                _ => {}
            }
        }
    }

    fn resolve_parameter_types(&mut self, parameters: &[Parameter]) -> Vec<Type> {
        parameters
            .iter()
            .map(|parameter| {
                self.declarations
                    .resolve_type(&parameter.parameter_type, self.diagnostics)
            })
            .collect()
    }

    fn resolve_needs(&mut self, references: &[EffectReference]) -> Vec<EffectKey> {
        let mut keys: Vec<EffectKey> = Vec::new();
        for reference in references {
            let Some(key) = self
                .declarations
                .resolve_effect_reference(reference, self.diagnostics)
            else {
                continue;
            };
            if keys.contains(&key) {
                self.error(format!("`{key}` is declared twice"), reference.span);
                continue;
            }
            keys.push(key);
        }
        keys
    }

    fn collect_function(&mut self, function: &FunctionDeclaration) {
        self.check_case("function", &function.name, Case::Snake);
        if self
            .declarations
            .functions
            .contains_key(&function.name.name)
        {
            self.declared_twice(&function.name);
            return;
        }
        let parameters = self.resolve_parameter_types(&function.parameters);
        let needs = self.resolve_needs(&function.needs);
        let return_type = self
            .declarations
            .resolve_type(&function.return_type, self.diagnostics);
        self.declarations.functions.insert(
            function.name.name.clone(),
            FunctionSignature {
                parameters,
                needs,
                return_type,
            },
        );
    }

    fn collect_handler(&mut self, handler: &HandlerDeclaration) {
        self.check_case("handler", &handler.name, Case::Snake);
        let name = &handler.name.name;
        let reserved = name == FAIL_TO_RESULT || self.declarations.imported_handlers.contains(name);
        if reserved || self.declarations.handlers.contains_key(name) {
            self.declared_twice(&handler.name);
            return;
        }
        let parameters = self.resolve_parameter_types(&handler.parameters);
        let needs = self.resolve_needs(&handler.needs);
        let Some(effect) = self
            .declarations
            .resolve_effect_reference(&handler.effect, self.diagnostics)
        else {
            return;
        };
        self.declarations.handlers.insert(
            name.clone(),
            HandlerSignature {
                parameters,
                needs,
                effect,
            },
        );
    }

    fn check_main(&mut self, program: &Program) {
        let main = program
            .declarations
            .iter()
            .find_map(|declaration| match declaration {
                Declaration::Function(function) if function.name.name == "main" => Some(function),
                _ => None,
            });
        let Some(main) = main else {
            self.error("missing `fn main() -> Unit`".to_string(), Span::new(0, 0));
            return;
        };
        let returns_unit = self
            .declarations
            .functions
            .get("main")
            .map(|signature| signature.return_type == Type::Unit);
        if !main.parameters.is_empty() || !main.needs.is_empty() || returns_unit != Some(true) {
            self.error(
                "`main` must take no parameters, need no effects and return Unit".to_string(),
                main.name.span,
            );
        }
    }
}
