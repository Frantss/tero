use crate::check::program::{Reference, TypeKind, VariantPayloadType};
use crate::check::types::{Constraint, Type};
use crate::resolve::DefinitionId;
use crate::span::Span;
use crate::syntax::ast::{
    ArrayRest, FieldPattern, Identifier, Pattern, PatternKind, PatternPayload,
};

use super::checker::BodyChecker;

impl BodyChecker<'_> {
    pub fn check_pattern(&mut self, pattern: &Pattern, expected: &Type) -> Type {
        let value = match &pattern.kind {
            PatternKind::Wildcard => expected.clone(),
            PatternKind::Binding(identifier) => {
                self.bind(&identifier.name, pattern.id, expected.clone());
                expected.clone()
            }
            PatternKind::Integer(_) => {
                self.unify_expected(&Type::Int, expected, pattern.span);
                Type::Int
            }
            PatternKind::Decimal(_) => {
                self.unify_expected(&Type::Decimal, expected, pattern.span);
                Type::Decimal
            }
            PatternKind::String(_) => {
                self.unify_expected(&Type::String, expected, pattern.span);
                Type::String
            }
            PatternKind::Boolean(_) => {
                self.unify_expected(&Type::Bool, expected, pattern.span);
                Type::Bool
            }
            PatternKind::Unit => {
                self.unify_expected(&Type::Unit, expected, pattern.span);
                Type::Unit
            }
            PatternKind::Constructor { name, payload } => {
                self.check_constructor_pattern(pattern, expected, name, payload)
            }
            PatternKind::AnonymousRecord { fields, rest } => {
                self.check_record_pattern(pattern, expected, fields, *rest, None)
            }
            PatternKind::Array { items, rest } => {
                self.check_array_pattern(pattern, expected, items, rest.as_ref())
            }
        };
        self.record_type(pattern.id, pattern.span, value.clone());
        value
    }

    fn check_constructor_pattern(
        &mut self,
        pattern: &Pattern,
        expected: &Type,
        name: &Identifier,
        payload: &PatternPayload,
    ) -> Type {
        if let Some(definition) = self.value_definition(&name.name, pattern.span.file) {
            if let crate::resolve::DefinitionKind::Variant { parent, .. } =
                self.program.definition(definition).kind
            {
                let payload_type = self
                    .environment
                    .variants
                    .get(&definition)
                    .map(|info| info.payload.clone())
                    .unwrap_or(VariantPayloadType::None);
                let substitution = self.instantiate_type_definition(parent);
                let variant_type = Type::Named {
                    definition: parent,
                    arguments: substitution.arguments(),
                };
                self.unify_expected(&variant_type, expected, pattern.span);
                self.record_reference(pattern.id, Reference::Definition(definition));
                self.record_instantiation(pattern.id, substitution.arguments());
                match &payload_type {
                    VariantPayloadType::None => {
                        if !matches!(payload, PatternPayload::None) {
                            self.error(format!("`{}` takes no value", name.name), pattern.span);
                        }
                    }
                    VariantPayloadType::Positional(positional) => {
                        let positional = substitution.apply(positional);
                        match payload {
                            PatternPayload::None => {
                                self.error(
                                    format!(
                                        "`{}` takes one value; write `{}(...)`",
                                        name.name, name.name
                                    ),
                                    pattern.span,
                                );
                            }
                            PatternPayload::Positional(inner) => {
                                self.check_pattern(inner, &positional);
                            }
                            PatternPayload::Fields { fields, .. } => {
                                self.error(
                                    format!(
                                        "`{}` takes one value; write `{}(...)`",
                                        name.name, name.name
                                    ),
                                    pattern.span,
                                );
                                for field in fields {
                                    self.check_pattern(&field.pattern, &Type::Never);
                                }
                            }
                        }
                    }
                    VariantPayloadType::Fields(declared) => {
                        let declared: Vec<(String, Type)> = declared
                            .iter()
                            .map(|(field, value)| (field.clone(), substitution.apply(value)))
                            .collect();
                        match payload {
                            PatternPayload::Fields { fields, rest } => {
                                self.check_field_patterns(
                                    &name.name,
                                    fields,
                                    *rest,
                                    &declared,
                                    pattern.span,
                                );
                            }
                            _ => {
                                self.error(
                                    format!(
                                        "`{}` has named fields; write `{} {{ ... }}`",
                                        name.name, name.name
                                    ),
                                    pattern.span,
                                );
                                if let PatternPayload::Positional(inner) = payload {
                                    self.check_pattern(inner, &Type::Never);
                                }
                            }
                        }
                    }
                }
                return variant_type;
            }
            return self.check_named_pattern(definition, pattern, expected, name, payload);
        }
        if let Some(definition) = self
            .program
            .file(pattern.span.file)
            .scope
            .types
            .get(&name.name)
            .copied()
        {
            return self.check_named_pattern(definition, pattern, expected, name, payload);
        }
        self.error(format!("unknown constructor `{}`", name.name), pattern.span);
        self.infer_pattern_children(payload);
        Type::Never
    }

    fn infer_pattern_children(&mut self, payload: &PatternPayload) {
        match payload {
            PatternPayload::None => {}
            PatternPayload::Positional(inner) => {
                self.check_pattern(inner, &Type::Never);
            }
            PatternPayload::Fields { fields, .. } => {
                for field in fields {
                    self.check_pattern(&field.pattern, &Type::Never);
                }
            }
        }
    }

    fn check_named_pattern(
        &mut self,
        definition: DefinitionId,
        pattern: &Pattern,
        expected: &Type,
        name: &Identifier,
        payload: &PatternPayload,
    ) -> Type {
        match self
            .environment
            .types
            .get(&definition)
            .map(|info| info.kind.clone())
        {
            Some(TypeKind::Record(declared)) => {
                let substitution = self.instantiate_type_definition(definition);
                let record_type = Type::Named {
                    definition,
                    arguments: substitution.arguments(),
                };
                self.unify_expected(&record_type, expected, pattern.span);
                self.record_reference(pattern.id, Reference::Definition(definition));
                self.record_instantiation(pattern.id, substitution.arguments());
                let declared: Vec<(String, Type)> = declared
                    .iter()
                    .map(|(field, value)| (field.clone(), substitution.apply(value)))
                    .collect();
                match payload {
                    PatternPayload::Fields { fields, rest } => {
                        self.check_field_patterns(
                            &name.name,
                            fields,
                            *rest,
                            &declared,
                            pattern.span,
                        );
                    }
                    _ => {
                        self.error(
                            format!(
                                "`{}` has named fields; write `{} {{ ... }}`",
                                name.name, name.name
                            ),
                            pattern.span,
                        );
                        self.infer_pattern_children(payload);
                    }
                }
                record_type
            }
            Some(TypeKind::Brand(underlying)) => {
                let substitution = self.instantiate_type_definition(definition);
                let brand_type = Type::Named {
                    definition,
                    arguments: substitution.arguments(),
                };
                self.unify_expected(&brand_type, expected, pattern.span);
                self.record_reference(pattern.id, Reference::Definition(definition));
                self.record_instantiation(pattern.id, substitution.arguments());
                match payload {
                    PatternPayload::Positional(inner) => {
                        let inner_type = substitution.apply(&underlying);
                        self.check_pattern(inner, &inner_type);
                    }
                    _ => {
                        self.error(
                            format!(
                                "`{}` takes one value; write `{}(...)`",
                                name.name, name.name
                            ),
                            pattern.span,
                        );
                        self.infer_pattern_children(payload);
                    }
                }
                brand_type
            }
            Some(TypeKind::Sum(_)) => {
                self.error(
                    format!("`{}` is a sum type; match one of its variants", name.name),
                    pattern.span,
                );
                self.infer_pattern_children(payload);
                Type::Never
            }
            _ => {
                self.error(format!("unknown constructor `{}`", name.name), pattern.span);
                self.infer_pattern_children(payload);
                Type::Never
            }
        }
    }

    fn check_record_pattern(
        &mut self,
        pattern: &Pattern,
        expected: &Type,
        fields: &[FieldPattern],
        rest: bool,
        _unused: Option<()>,
    ) -> Type {
        let resolved = self.inference.resolve(expected);
        match resolved {
            Type::AnonymousRecord(declared) => {
                let display = self
                    .names()
                    .display(&Type::AnonymousRecord(declared.clone()));
                self.check_field_patterns(&display, fields, rest, &declared, pattern.span);
                Type::AnonymousRecord(declared)
            }
            Type::Named {
                ref definition,
                ref arguments,
            } => match self
                .environment
                .types
                .get(definition)
                .map(|info| info.kind.clone())
            {
                Some(TypeKind::Record(declared)) => {
                    let substitution = self.definition_substitution(*definition, arguments);
                    let declared: Vec<(String, Type)> = declared
                        .iter()
                        .map(|(field, value)| (field.clone(), substitution.apply(value)))
                        .collect();
                    let display = self.program.definition(*definition).name.clone();
                    self.check_field_patterns(&display, fields, rest, &declared, pattern.span);
                    Type::Named {
                        definition: *definition,
                        arguments: arguments.clone(),
                    }
                }
                _ => {
                    let display = self.names().display(&resolved);
                    self.error(
                        format!("`{display}` is not a record; a pattern can't take its fields"),
                        pattern.span,
                    );
                    for field in fields {
                        self.check_pattern(&field.pattern, &Type::Never);
                    }
                    resolved
                }
            },
            Type::Parameter(parameter) => match self.constraint_of(parameter) {
                Constraint::Shape(declared) => {
                    let display = self.parameter_name(parameter);
                    self.check_field_patterns(&display, fields, rest, &declared, pattern.span);
                    resolved
                }
                _ => {
                    let display = self.parameter_name(parameter);
                    self.error(
                        format!("`{display}` is not a record; a pattern can't take its fields"),
                        pattern.span,
                    );
                    for field in fields {
                        self.check_pattern(&field.pattern, &Type::Never);
                    }
                    resolved
                }
            },
            Type::Variable(_) => {
                self.error("can't infer the record type of this pattern", pattern.span);
                for field in fields {
                    self.check_pattern(&field.pattern, &Type::Never);
                }
                resolved
            }
            other => {
                let display = self.names().display(&other);
                self.error(
                    format!("`{display}` is not a record; a pattern can't take its fields"),
                    pattern.span,
                );
                for field in fields {
                    self.check_pattern(&field.pattern, &Type::Never);
                }
                other
            }
        }
    }

    fn check_field_patterns(
        &mut self,
        display: &str,
        fields: &[FieldPattern],
        rest: bool,
        declared: &[(String, Type)],
        span: Span,
    ) {
        for field in fields {
            match declared.iter().find(|(name, _)| name == &field.name.name) {
                Some((_, value)) => {
                    self.check_pattern(&field.pattern, value);
                }
                None => {
                    self.error(
                        format!("`{display}` has no field `{}`", field.name.name),
                        field.name.span,
                    );
                    self.check_pattern(&field.pattern, &Type::Never);
                }
            }
        }
        if rest {
            return;
        }
        for (name, _) in declared {
            if fields.iter().any(|field| &field.name.name == name) {
                continue;
            }
            self.error(
                format!(
                    "pattern for `{display}` does not mention field `{name}`; add it or end with `...`"
                ),
                span,
            );
        }
    }

    fn check_array_pattern(
        &mut self,
        pattern: &Pattern,
        expected: &Type,
        items: &[Pattern],
        rest: Option<&ArrayRest>,
    ) -> Type {
        let element_type = match self.inference.resolve(expected) {
            Type::Array(inner) => *inner,
            Type::Variable(_) => {
                let inner = self.inference.fresh_type();
                let array = Type::Array(Box::new(inner.clone()));
                let _ = self.inference.unify(expected, &array);
                inner
            }
            other => {
                let inner = self.inference.fresh_type();
                let array = Type::Array(Box::new(inner.clone()));
                self.unify_expected(&array, &other, pattern.span);
                inner
            }
        };
        for item in items {
            self.check_pattern(item, &element_type);
        }
        if let Some(rest) = rest
            && let ArrayRest::Bind(binding) = rest
        {
            let array = Type::Array(Box::new(element_type.clone()));
            self.check_pattern(binding, &array);
        }
        Type::Array(Box::new(element_type))
    }
}
