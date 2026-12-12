use crate::check::program::TypeKind;
use crate::check::types::{EffectSet, EffectVariable, Type, TypeArgument, TypeParameterId};
use crate::core::ir;
use crate::resolve::{DefinitionId, DefinitionKind};
use crate::syntax::ast::{self, NodeId};

use super::Lowerer;

impl<'a> Lowerer<'a> {
    pub(super) fn type_of(&self, id: NodeId) -> Type {
        self.checked
            .types
            .get(&id)
            .cloned()
            .expect("the checker types every node")
    }

    pub(super) fn type_kind(&self, definition: DefinitionId) -> &'a TypeKind {
        &self
            .checked
            .environment
            .types
            .get(&definition)
            .expect("every named type is in the environment")
            .kind
    }

    pub(super) fn type_parameter(
        &self,
        parameter: TypeParameterId,
    ) -> &'a crate::check::types::TypeParameterInfo {
        &self.checked.environment.type_parameters[parameter.0 as usize]
    }

    pub(super) fn representation<'b>(&'b self, value: &'b Type) -> &'b Type {
        match value {
            Type::NonZero(inner) => self.representation(inner),
            Type::Named { definition, .. } => match self.type_kind(*definition) {
                TypeKind::Brand(inner) => self.representation(inner),
                _ => value,
            },
            _ => value,
        }
    }

    pub(super) fn erases(&self, value: &Type) -> bool {
        match value {
            Type::NonZero(_) => true,
            Type::Named { definition, .. } => {
                matches!(self.type_kind(*definition), TypeKind::Brand(_))
            }
            _ => false,
        }
    }

    pub(super) fn equality(&self, value: &Type) -> ir::Equality {
        match self.representation(value) {
            Type::Bool | Type::Int | Type::Float | Type::String | Type::Unit => {
                ir::Equality::Primitive
            }
            Type::Decimal => ir::Equality::Decimal,
            Type::Named { definition, .. } => match self.type_kind(*definition) {
                TypeKind::Sum(variants)
                    if variants.iter().all(|variant| {
                        matches!(
                            self.checked
                                .environment
                                .variants
                                .get(variant)
                                .expect("every variant is in the environment")
                                .payload,
                            crate::check::program::VariantPayloadType::None
                        )
                    }) =>
                {
                    ir::Equality::Tag
                }
                _ => ir::Equality::Structural,
            },
            _ => ir::Equality::Structural,
        }
    }

    pub(super) fn comparison(&self, value: &Type) -> ir::Comparison {
        match self.representation(value) {
            Type::Decimal => ir::Comparison::Decimal,
            _ => ir::Comparison::Primitive,
        }
    }

    pub(super) fn variant_index(&self, definition: DefinitionId) -> u32 {
        match self.checked.program.definition(definition).kind {
            DefinitionKind::Variant { index, .. } => index,
            _ => panic!("a variant reference names a variant"),
        }
    }

    pub(super) fn variant_payload(
        &self,
        definition: DefinitionId,
    ) -> &'a crate::check::program::VariantPayloadType {
        &self
            .checked
            .environment
            .variants
            .get(&definition)
            .expect("every variant is in the environment")
            .payload
    }

    pub(super) fn record_fields(&self, definition: DefinitionId) -> Vec<(String, Type)> {
        match self.type_kind(definition) {
            TypeKind::Record(fields) => fields.clone(),
            _ => panic!("a record reference names a record type"),
        }
    }

    pub(super) fn reference_definition(&self, id: NodeId) -> DefinitionId {
        match self.checked.references.get(&id) {
            Some(crate::check::program::Reference::Definition(definition)) => *definition,
            _ => panic!("the checker resolves every constructor reference"),
        }
    }

    pub(super) fn field_type_of(&self, record_type: &Type, field: &str) -> Type {
        match self.representation(record_type) {
            Type::AnonymousRecord(fields) => fields
                .iter()
                .find(|(name, _)| name == field)
                .map(|(_, value)| value.clone())
                .unwrap_or(Type::Unit),
            Type::Named { definition, .. } => match self.type_kind(*definition) {
                TypeKind::Record(fields) => fields
                    .iter()
                    .find(|(name, _)| name == field)
                    .map(|(_, value)| value.clone())
                    .unwrap_or(Type::Unit),
                _ => Type::Unit,
            },
            _ => Type::Unit,
        }
    }

    pub(super) fn variant_field_names(&self, definition: DefinitionId) -> Vec<String> {
        match self.variant_payload(definition) {
            crate::check::program::VariantPayloadType::Fields(fields) => {
                fields.iter().map(|(name, _)| name.clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn is_descending(&self, definition: DefinitionId) -> bool {
        let definition = self.checked.program.definition(definition);
        definition.name == "Descending"
            && self.checked.program.module(definition.module).path.0 == "std/order"
    }

    pub(super) fn function_parameters(&self, definition: DefinitionId) -> Vec<String> {
        let item = match self.checked.program.definition(definition).kind {
            DefinitionKind::Function { item, .. } => item,
            _ => return Vec::new(),
        };
        match self.checked.program.item(item) {
            ast::Item::Function(declaration) => declaration
                .parameters
                .iter()
                .map(|parameter| match &parameter.pattern.kind {
                    ast::PatternKind::Binding(identifier) => identifier.name.clone(),
                    _ => "value".to_string(),
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

pub(super) fn effects_present(
    effects: &EffectSet,
    parameters: &[TypeParameterId],
    instantiations: &[TypeArgument],
) -> bool {
    if !effects.instances.is_empty() {
        return true;
    }
    effects.variables.iter().any(|variable| match variable {
        EffectVariable::Parameter(parameter) => {
            match parameters
                .iter()
                .position(|candidate| candidate == parameter)
                .and_then(|index| instantiations.get(index))
            {
                Some(TypeArgument::Effects(set)) => !set.is_empty(),
                _ => true,
            }
        }
        EffectVariable::Inference(_) => true,
    })
}

pub(super) fn block_has_with(block: &ast::Block) -> bool {
    block.statements.iter().any(statement_has_with)
}

fn statement_has_with(statement: &ast::Statement) -> bool {
    match statement {
        ast::Statement::Let(statement) => expression_has_with(&statement.value),
        ast::Statement::With(_) => true,
        ast::Statement::Return(statement) => expression_has_with(&statement.value),
        ast::Statement::Expression(statement) => expression_has_with(&statement.expression),
    }
}

pub(super) fn body_has_with(body: &ast::Body) -> bool {
    match body {
        ast::Body::Expression(expression) => expression_has_with(expression),
        ast::Body::Block(block) => block_has_with(block),
    }
}

pub(super) fn expression_has_with(expression: &ast::Expression) -> bool {
    match &expression.kind {
        ast::ExpressionKind::Integer(_)
        | ast::ExpressionKind::Float(_)
        | ast::ExpressionKind::Decimal(_)
        | ast::ExpressionKind::Boolean(_)
        | ast::ExpressionKind::Unit
        | ast::ExpressionKind::Name(_)
        | ast::ExpressionKind::Constructor(_)
        | ast::ExpressionKind::Qualified { .. } => false,
        ast::ExpressionKind::String(parts) => parts.iter().any(|part| match part {
            ast::StringPart::Literal(_) => false,
            ast::StringPart::Interpolation(expression) => expression_has_with(expression),
        }),
        ast::ExpressionKind::Field { record, .. } => expression_has_with(record),
        ast::ExpressionKind::Call { arguments, .. } => arguments.iter().any(expression_has_with),
        ast::ExpressionKind::Array(elements) => elements.iter().any(element_has_with),
        ast::ExpressionKind::Map(elements) => elements.iter().any(|element| match element {
            ast::MapElement::Entry { key, value } => {
                expression_has_with(key) || expression_has_with(value)
            }
            ast::MapElement::Spread(expression) => expression_has_with(expression),
        }),
        ast::ExpressionKind::Set(elements) => elements.iter().any(element_has_with),
        ast::ExpressionKind::Record { fields, .. } => fields.iter().any(|field| match field {
            ast::FieldInitializer::Field { value, .. } => expression_has_with(value),
            ast::FieldInitializer::Spread(expression) => expression_has_with(expression),
        }),
        ast::ExpressionKind::Unary { operand, .. } => expression_has_with(operand),
        ast::ExpressionKind::Binary { left, right, .. } => {
            expression_has_with(left) || expression_has_with(right)
        }
        ast::ExpressionKind::Pipe { head, steps } => {
            expression_has_with(head)
                || steps
                    .iter()
                    .any(|step| step.arguments.iter().any(expression_has_with))
        }
        ast::ExpressionKind::Lambda(_) => false,
        ast::ExpressionKind::Match { scrutinees, arms } => {
            scrutinees.iter().any(expression_has_with)
                || arms.iter().any(|arm| {
                    arm.guard.as_ref().is_some_and(expression_has_with) || body_has_with(&arm.body)
                })
        }
        ast::ExpressionKind::With { .. } => true,
        ast::ExpressionKind::Abort(value) => expression_has_with(value),
        ast::ExpressionKind::Then { state, action } => {
            expression_has_with(state) || expression_has_with(action)
        }
    }
}

fn element_has_with(element: &ast::Element) -> bool {
    match element {
        ast::Element::Item(expression) => expression_has_with(expression),
        ast::Element::Spread(expression) => expression_has_with(expression),
    }
}

pub(super) fn function_waits(
    checked: &crate::check::program::CheckedProgram,
    definition: DefinitionId,
) -> bool {
    let signature = checked
        .environment
        .functions
        .get(&definition)
        .expect("every function is in the environment");
    if !signature.effects.is_empty() {
        return true;
    }
    match checked.program.definition(definition).kind {
        DefinitionKind::Function { item, .. } => match checked.program.item(item) {
            ast::Item::Function(declaration) => {
                declaration.body.as_ref().is_some_and(block_has_with)
            }
            _ => false,
        },
        _ => false,
    }
}

pub(super) fn lambda_waits(
    checked: &crate::check::program::CheckedProgram,
    id: NodeId,
    lambda: &ast::Lambda,
) -> bool {
    if checked
        .lambda_effects
        .get(&id)
        .is_some_and(|effects| !effects.is_empty())
    {
        return true;
    }
    body_has_with(&lambda.body)
}
