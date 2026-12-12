use crate::check::program::{BodyResults, Environment, Reference, TypeKind, VariantPayloadType};
use crate::check::types::{FunctionType, Type, TypeArgument, TypeParameterId};
use crate::diagnostic::Diagnostic;
use crate::resolve::{DefinitionId, ResolvedProgram};
use crate::syntax::ast::{
    Block, Body, Expression, ExpressionKind, FieldPattern, Item, MatchArm, Pattern, PatternKind,
    PatternPayload, Statement,
};

pub fn check_matches(
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for file in &program.files {
        for item in &file.ast.items {
            check_item(item, program, environment, results, &mut diagnostics);
        }
    }
    diagnostics
}

fn check_item(
    item: &Item,
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match item {
        Item::Import(_)
        | Item::Layer(_)
        | Item::Layers(_)
        | Item::Export(_)
        | Item::Type(_)
        | Item::TypeAlias(_)
        | Item::Effect(_) => {}
        Item::Function(declaration) => {
            if let Some(body) = &declaration.body {
                check_block(body, program, environment, results, diagnostics);
            }
        }
        Item::Handler(declaration) => {
            let Some(body) = &declaration.body else {
                return;
            };
            for statement in &body.setup {
                check_expression(&statement.value, program, environment, results, diagnostics);
            }
            for operation in &body.operations {
                check_block(&operation.body, program, environment, results, diagnostics);
            }
            if let Some(finally) = &body.finally {
                check_block(&finally.body, program, environment, results, diagnostics);
            }
        }
        Item::HandlerGroup(declaration) => {
            for application in &declaration.handlers {
                for argument in &application.arguments {
                    check_expression(argument, program, environment, results, diagnostics);
                }
            }
        }
        Item::Machine(declaration) => {
            check_block(
                &declaration.initial.body,
                program,
                environment,
                results,
                diagnostics,
            );
            check_block(
                &declaration.transition.body,
                program,
                environment,
                results,
                diagnostics,
            );
        }
    }
}

fn check_block(
    block: &Block,
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for statement in &block.statements {
        match statement {
            Statement::Let(statement) => {
                check_expression(&statement.value, program, environment, results, diagnostics)
            }
            Statement::With(statement) => {
                for argument in &statement.handler.arguments {
                    check_expression(argument, program, environment, results, diagnostics);
                }
            }
            Statement::Return(statement) => {
                check_expression(&statement.value, program, environment, results, diagnostics)
            }
            Statement::Expression(statement) => check_expression(
                &statement.expression,
                program,
                environment,
                results,
                diagnostics,
            ),
        }
    }
}

fn check_body(
    body: &Body,
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match body {
        Body::Expression(expression) => {
            check_expression(expression, program, environment, results, diagnostics)
        }
        Body::Block(block) => check_block(block, program, environment, results, diagnostics),
    }
}

fn check_match(
    expression: &Expression,
    scrutinees: &[Expression],
    arms: &[MatchArm],
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(column_types) = column_types(scrutinees, arms, results) else {
        return;
    };
    if arms
        .iter()
        .any(|arm| arm.patterns.len() != column_types.len())
    {
        return;
    }
    let rows: Vec<(&MatchArm, Vec<Test>)> = arms
        .iter()
        .map(|arm| {
            (
                arm,
                row_of(arm, &column_types, program, environment, results),
            )
        })
        .collect();
    let mut uncovered_rows: Vec<Vec<Test>> = Vec::new();
    for (arm, row) in &rows {
        if arm.guard.is_none() {
            uncovered_rows.push(row.clone());
        }
    }
    if let Some(witness) = missing(&uncovered_rows, &column_types, program, environment) {
        let printed: Vec<String> = witness.iter().map(print_test).collect();
        diagnostics.push(Diagnostic::new(
            format!(
                "non-exhaustive match: `{}` is not covered",
                printed.join(", ")
            ),
            expression.span,
        ));
    }
    let mut covered: Vec<Vec<Test>> = Vec::new();
    for (arm, row) in &rows {
        if !useful(&covered, row, &column_types, program, environment) {
            diagnostics.push(Diagnostic::new(
                "this arm can never match; the arms above cover it",
                arm.span,
            ));
        }
        if arm.guard.is_none() {
            covered.push(row.clone());
        }
    }
}

fn column_types(
    scrutinees: &[Expression],
    arms: &[MatchArm],
    results: &BodyResults,
) -> Option<Vec<Type>> {
    scrutinees
        .iter()
        .enumerate()
        .map(|(index, scrutinee)| {
            results.types.get(&scrutinee.id).cloned().or_else(|| {
                arms.first()
                    .and_then(|arm| arm.patterns.get(index))
                    .and_then(|pattern| results.types.get(&pattern.id).cloned())
            })
        })
        .collect()
}

fn row_of(
    arm: &MatchArm,
    column_types: &[Type],
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
) -> Vec<Test> {
    arm.patterns
        .iter()
        .zip(column_types)
        .map(|(pattern, value_type)| test_of(pattern, value_type, program, environment, results))
        .collect()
}

fn check_expression(
    expression: &Expression,
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match &expression.kind {
        ExpressionKind::Integer(_)
        | ExpressionKind::Float(_)
        | ExpressionKind::Decimal(_)
        | ExpressionKind::Boolean(_)
        | ExpressionKind::Unit
        | ExpressionKind::Name(_)
        | ExpressionKind::Constructor(_)
        | ExpressionKind::Qualified { .. } => {}
        ExpressionKind::String(parts) => {
            for part in parts {
                if let crate::syntax::ast::StringPart::Interpolation(value) = part {
                    check_expression(value, program, environment, results, diagnostics);
                }
            }
        }
        ExpressionKind::Field { record, .. } => {
            check_expression(record, program, environment, results, diagnostics)
        }
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                check_expression(argument, program, environment, results, diagnostics);
            }
        }
        ExpressionKind::Record { fields, .. } => {
            for field in fields {
                match field {
                    crate::syntax::ast::FieldInitializer::Field { value, .. }
                    | crate::syntax::ast::FieldInitializer::Spread(value) => {
                        check_expression(value, program, environment, results, diagnostics);
                    }
                }
            }
        }
        ExpressionKind::Array(elements) | ExpressionKind::Set(elements) => {
            for element in elements {
                match element {
                    crate::syntax::ast::Element::Item(value)
                    | crate::syntax::ast::Element::Spread(value) => {
                        check_expression(value, program, environment, results, diagnostics);
                    }
                }
            }
        }
        ExpressionKind::Map(elements) => {
            for element in elements {
                match element {
                    crate::syntax::ast::MapElement::Entry { key, value } => {
                        check_expression(key, program, environment, results, diagnostics);
                        check_expression(value, program, environment, results, diagnostics);
                    }
                    crate::syntax::ast::MapElement::Spread(value) => {
                        check_expression(value, program, environment, results, diagnostics)
                    }
                }
            }
        }
        ExpressionKind::Unary { operand, .. } => {
            check_expression(operand, program, environment, results, diagnostics)
        }
        ExpressionKind::Binary { left, right, .. } => {
            check_expression(left, program, environment, results, diagnostics);
            check_expression(right, program, environment, results, diagnostics);
        }
        ExpressionKind::Pipe { head, steps } => {
            check_expression(head, program, environment, results, diagnostics);
            for step in steps {
                for argument in &step.arguments {
                    check_expression(argument, program, environment, results, diagnostics);
                }
            }
        }
        ExpressionKind::Lambda(lambda) => {
            check_body(&lambda.body, program, environment, results, diagnostics)
        }
        ExpressionKind::Match { scrutinees, arms } => {
            for scrutinee in scrutinees {
                check_expression(scrutinee, program, environment, results, diagnostics);
            }
            check_match(
                expression,
                scrutinees,
                arms,
                program,
                environment,
                results,
                diagnostics,
            );
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    check_expression(guard, program, environment, results, diagnostics);
                }
                check_body(&arm.body, program, environment, results, diagnostics);
            }
        }
        ExpressionKind::With { handlers, body } => {
            for handler in handlers {
                for argument in &handler.arguments {
                    check_expression(argument, program, environment, results, diagnostics);
                }
            }
            check_block(body, program, environment, results, diagnostics);
        }
        ExpressionKind::Abort(value) => {
            check_expression(value, program, environment, results, diagnostics)
        }
        ExpressionKind::Then { state, action } => {
            check_expression(state, program, environment, results, diagnostics);
            check_expression(action, program, environment, results, diagnostics);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Test {
    Wildcard,
    Bool(bool),
    Unit,
    Literal(String),
    Variant {
        definition: DefinitionId,
        name: String,
        fields: Vec<Test>,
        field_names: Vec<String>,
        positional: bool,
    },
    Record {
        definition: Option<DefinitionId>,
        name: Option<String>,
        fields: Vec<(String, Test)>,
    },
    Brand {
        definition: DefinitionId,
        name: String,
        inner: Box<Test>,
    },
    Array {
        items: Vec<Test>,
        rest: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
enum Head {
    Bool(bool),
    Unit,
    Variant(DefinitionId),
    Record(Option<DefinitionId>),
    Brand(DefinitionId),
}

#[derive(Debug, Clone)]
struct Constructor {
    head: Head,
    name: String,
    field_names: Vec<String>,
    field_types: Vec<Type>,
    positional: bool,
}

fn test_of(
    pattern: &Pattern,
    value_type: &Type,
    program: &ResolvedProgram,
    environment: &Environment,
    results: &BodyResults,
) -> Test {
    match &pattern.kind {
        PatternKind::Wildcard | PatternKind::Binding(_) => Test::Wildcard,
        PatternKind::Integer(text) => Test::Literal(normalize_integer(text)),
        PatternKind::Decimal(text) => Test::Literal(normalize_decimal(text)),
        PatternKind::String(text) => Test::Literal(format!("{text:?}")),
        PatternKind::Boolean(value) => Test::Bool(*value),
        PatternKind::Unit => Test::Unit,
        PatternKind::Constructor { payload, .. } => {
            let Some(Reference::Definition(definition)) = results.references.get(&pattern.id)
            else {
                return Test::Wildcard;
            };
            if environment.variants.contains_key(definition) {
                let Some(info) = environment.variants.get(definition) else {
                    return Test::Wildcard;
                };
                let name = definition_name(program, *definition);
                let (fields, field_names, positional) = variant_fields(
                    &info.payload,
                    payload,
                    value_type,
                    environment,
                    program,
                    results,
                );
                Test::Variant {
                    definition: *definition,
                    name,
                    fields,
                    field_names,
                    positional,
                }
            } else {
                match environment.types.get(definition).map(|info| &info.kind) {
                    Some(TypeKind::Record(fields)) => {
                        let name = definition_name(program, *definition);
                        let values = named_fields(
                            fields,
                            payload,
                            value_type,
                            environment,
                            program,
                            results,
                        );
                        Test::Record {
                            definition: Some(*definition),
                            name: Some(name),
                            fields: values,
                        }
                    }
                    Some(TypeKind::Brand(inner)) => {
                        let name = definition_name(program, *definition);
                        let inner =
                            apply_type(inner, &substitution_of_type(environment, value_type));
                        let value = match payload {
                            PatternPayload::Positional(inner_pattern) => {
                                test_of(inner_pattern, &inner, program, environment, results)
                            }
                            _ => Test::Wildcard,
                        };
                        Test::Brand {
                            definition: *definition,
                            name,
                            inner: Box::new(value),
                        }
                    }
                    _ => Test::Wildcard,
                }
            }
        }
        PatternKind::AnonymousRecord { fields, .. } => {
            let (definition, name, field_types) = match value_type {
                Type::Named {
                    definition,
                    arguments,
                } => match environment.types.get(definition).map(|info| &info.kind) {
                    Some(TypeKind::Record(declared)) => {
                        let substitution = substitution_for(environment, *definition, arguments);
                        (
                            Some(*definition),
                            Some(definition_name(program, *definition)),
                            declared
                                .iter()
                                .map(|(name, field_type)| {
                                    (name.clone(), apply_type(field_type, &substitution))
                                })
                                .collect(),
                        )
                    }
                    _ => (None, None, unit_field_types(fields)),
                },
                Type::AnonymousRecord(declared) => (None, None, declared.clone()),
                _ => (None, None, unit_field_types(fields)),
            };
            let values = anonymous_fields(&field_types, fields, environment, program, results);
            Test::Record {
                definition,
                name,
                fields: values,
            }
        }
        PatternKind::Array { items, rest } => {
            let element = match value_type {
                Type::Array(element) => element.as_ref().clone(),
                _ => Type::Unit,
            };
            Test::Array {
                items: items
                    .iter()
                    .map(|item| test_of(item, &element, program, environment, results))
                    .collect(),
                rest: rest.is_some(),
            }
        }
    }
}

fn definition_name(program: &ResolvedProgram, definition: DefinitionId) -> String {
    program
        .definitions
        .get(definition.0 as usize)
        .map_or_else(|| "_".to_string(), |definition| definition.name.clone())
}

fn normalize_integer(text: &str) -> String {
    let (negative, digits) = split_sign(text);
    let digits = digits.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    if digits == "0" {
        "0".to_string()
    } else if negative {
        format!("-{digits}")
    } else {
        digits.to_string()
    }
}

fn normalize_decimal(text: &str) -> String {
    let (negative, rest) = split_sign(text);
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let fraction = fraction.trim_end_matches('0');
    if whole == "0" && fraction.is_empty() {
        return "0".to_string();
    }
    if fraction.is_empty() {
        if negative {
            format!("-{whole}")
        } else {
            whole.to_string()
        }
    } else if negative {
        format!("-{whole}.{fraction}")
    } else {
        format!("{whole}.{fraction}")
    }
}

fn split_sign(text: &str) -> (bool, &str) {
    match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    }
}

fn substitution_of_type(
    environment: &Environment,
    value_type: &Type,
) -> Vec<(TypeParameterId, Type)> {
    match value_type {
        Type::Named {
            definition,
            arguments,
        } => substitution_for(environment, *definition, arguments),
        _ => Vec::new(),
    }
}

fn substitution_for(
    environment: &Environment,
    definition: DefinitionId,
    arguments: &[TypeArgument],
) -> Vec<(TypeParameterId, Type)> {
    let Some(info) = environment.types.get(&definition) else {
        return Vec::new();
    };
    info.type_parameters
        .iter()
        .copied()
        .zip(arguments)
        .filter_map(|(parameter, argument)| match argument {
            TypeArgument::Type(value) => Some((parameter, value.clone())),
            TypeArgument::Effects(_) => None,
        })
        .collect()
}

fn apply_type(value: &Type, substitution: &[(TypeParameterId, Type)]) -> Type {
    match value {
        Type::Parameter(parameter) => substitution
            .iter()
            .find(|(candidate, _)| candidate == parameter)
            .map_or_else(|| value.clone(), |(_, replacement)| replacement.clone()),
        Type::NonZero(inner) => Type::NonZero(Box::new(apply_type(inner, substitution))),
        Type::Array(inner) => Type::Array(Box::new(apply_type(inner, substitution))),
        Type::Map(key, item) => Type::Map(
            Box::new(apply_type(key, substitution)),
            Box::new(apply_type(item, substitution)),
        ),
        Type::Set(inner) => Type::Set(Box::new(apply_type(inner, substitution))),
        Type::Named {
            definition,
            arguments,
        } => Type::Named {
            definition: *definition,
            arguments: arguments
                .iter()
                .map(|argument| match argument {
                    TypeArgument::Type(inner) => {
                        TypeArgument::Type(apply_type(inner, substitution))
                    }
                    TypeArgument::Effects(effects) => TypeArgument::Effects(effects.clone()),
                })
                .collect(),
        },
        Type::AnonymousRecord(fields) => Type::AnonymousRecord(
            fields
                .iter()
                .map(|(name, field_type)| (name.clone(), apply_type(field_type, substitution)))
                .collect(),
        ),
        Type::Function(function) => Type::Function(Box::new(FunctionType {
            parameters: function
                .parameters
                .iter()
                .map(|parameter| apply_type(parameter, substitution))
                .collect(),
            effects: function.effects.clone(),
            result: apply_type(&function.result, substitution),
        })),
        _ => value.clone(),
    }
}

fn variant_fields(
    payload: &VariantPayloadType,
    pattern: &PatternPayload,
    value_type: &Type,
    environment: &Environment,
    program: &ResolvedProgram,
    results: &BodyResults,
) -> (Vec<Test>, Vec<String>, bool) {
    let substitution = substitution_of_type(environment, value_type);
    match payload {
        VariantPayloadType::None => (Vec::new(), Vec::new(), false),
        VariantPayloadType::Positional(field_type) => {
            let field_type = apply_type(field_type, &substitution);
            let value = match pattern {
                PatternPayload::Positional(inner) => {
                    test_of(inner, &field_type, program, environment, results)
                }
                _ => Test::Wildcard,
            };
            (vec![value], Vec::new(), true)
        }
        VariantPayloadType::Fields(fields) => {
            let names: Vec<String> = fields.iter().map(|(name, _)| name.clone()).collect();
            let types: Vec<Type> = fields
                .iter()
                .map(|(_, field_type)| apply_type(field_type, &substitution))
                .collect();
            let values = named_tests(&names, &types, pattern, environment, program, results);
            (values, names, false)
        }
    }
}

fn named_fields(
    fields: &[(String, Type)],
    pattern: &PatternPayload,
    value_type: &Type,
    environment: &Environment,
    program: &ResolvedProgram,
    results: &BodyResults,
) -> Vec<(String, Test)> {
    let substitution = substitution_of_type(environment, value_type);
    let names: Vec<String> = fields.iter().map(|(name, _)| name.clone()).collect();
    let types: Vec<Type> = fields
        .iter()
        .map(|(_, field_type)| apply_type(field_type, &substitution))
        .collect();
    let values = named_tests(&names, &types, pattern, environment, program, results);
    names.into_iter().zip(values).collect()
}

fn unit_field_types(patterns: &[FieldPattern]) -> Vec<(String, Type)> {
    patterns
        .iter()
        .map(|field| (field.name.name.clone(), Type::Unit))
        .collect()
}

fn anonymous_fields(
    fields: &[(String, Type)],
    patterns: &[FieldPattern],
    environment: &Environment,
    program: &ResolvedProgram,
    results: &BodyResults,
) -> Vec<(String, Test)> {
    fields
        .iter()
        .map(|(name, value_type)| {
            let value = patterns
                .iter()
                .find(|field| field.name.name == *name)
                .map_or(Test::Wildcard, |field| {
                    test_of(&field.pattern, value_type, program, environment, results)
                });
            (name.clone(), value)
        })
        .collect()
}

fn named_tests(
    names: &[String],
    types: &[Type],
    pattern: &PatternPayload,
    environment: &Environment,
    program: &ResolvedProgram,
    results: &BodyResults,
) -> Vec<Test> {
    names
        .iter()
        .zip(types)
        .map(|(name, value_type)| match pattern {
            PatternPayload::Fields { fields, .. } => fields
                .iter()
                .find(|field| field.name.name == *name)
                .map_or(Test::Wildcard, |field| {
                    test_of(&field.pattern, value_type, program, environment, results)
                }),
            _ => Test::Wildcard,
        })
        .collect()
}

fn array_element_type(value: &Type) -> Type {
    match value {
        Type::Array(element) => element.as_ref().clone(),
        _ => Type::Unit,
    }
}

fn max_array_items(matrix: &[Vec<Test>]) -> usize {
    matrix
        .iter()
        .filter_map(|row| match row.first() {
            Some(Test::Array { items, .. }) => Some(items.len()),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

fn missing(
    matrix: &[Vec<Test>],
    types: &[Type],
    program: &ResolvedProgram,
    environment: &Environment,
) -> Option<Vec<Test>> {
    if matrix.is_empty() {
        return Some(vec![Test::Wildcard; types.len()]);
    }
    let (first, rest_types) = types.split_first()?;
    if matches!(first, Type::Array(_)) {
        let element = array_element_type(first);
        let maximum = max_array_items(matrix);
        for length in 0..=maximum + 1 {
            let specialized: Vec<Vec<Test>> = matrix
                .iter()
                .filter_map(|row| {
                    let mut specialized = specialize_array(&row[0], length)?;
                    specialized.extend_from_slice(&row[1..]);
                    Some(specialized)
                })
                .collect();
            let mut field_types = vec![element.clone(); length];
            field_types.extend_from_slice(rest_types);
            if let Some(witness) = missing(&specialized, &field_types, program, environment) {
                let mut result = vec![Test::Array {
                    items: witness[..length].to_vec(),
                    rest: length > maximum,
                }];
                result.extend_from_slice(&witness[length..]);
                return Some(result);
            }
        }
        return None;
    }
    match universe(program, environment, first) {
        Some(constructors) => {
            if !has_constructor_head(matrix) {
                return default_witness(matrix, rest_types, program, environment);
            }
            for constructor in constructors {
                let specialized = specialize(matrix, &constructor);
                let mut field_types = constructor.field_types.clone();
                field_types.extend_from_slice(rest_types);
                if let Some(witness) = missing(&specialized, &field_types, program, environment) {
                    let arity = constructor.field_types.len();
                    let mut result =
                        vec![constructor_witness(&constructor, witness[..arity].to_vec())];
                    result.extend_from_slice(&witness[arity..]);
                    return Some(result);
                }
            }
            None
        }
        None => default_witness(matrix, rest_types, program, environment),
    }
}

fn default_witness(
    matrix: &[Vec<Test>],
    rest_types: &[Type],
    program: &ResolvedProgram,
    environment: &Environment,
) -> Option<Vec<Test>> {
    let defaults = default_matrix(matrix);
    let mut witness = missing(&defaults, rest_types, program, environment)?;
    witness.insert(0, Test::Wildcard);
    Some(witness)
}

fn default_matrix(matrix: &[Vec<Test>]) -> Vec<Vec<Test>> {
    matrix
        .iter()
        .filter(|row| matches!(row.first(), Some(Test::Wildcard)))
        .map(|row| row[1..].to_vec())
        .collect()
}

fn test_head(test: &Test) -> Option<Head> {
    match test {
        Test::Bool(flag) => Some(Head::Bool(*flag)),
        Test::Unit => Some(Head::Unit),
        Test::Variant { definition, .. } => Some(Head::Variant(*definition)),
        Test::Record { definition, .. } => Some(Head::Record(*definition)),
        Test::Brand { definition, .. } => Some(Head::Brand(*definition)),
        Test::Wildcard | Test::Literal(_) | Test::Array { .. } => None,
    }
}

fn has_constructor_head(matrix: &[Vec<Test>]) -> bool {
    matrix
        .iter()
        .any(|row| row.first().and_then(test_head).is_some())
}

fn heads_cover(matrix: &[Vec<Test>], constructors: &[Constructor]) -> bool {
    constructors.iter().all(|constructor| {
        matrix
            .iter()
            .any(|row| row.first().and_then(test_head) == Some(constructor.head.clone()))
    })
}

fn useful(
    matrix: &[Vec<Test>],
    vector: &[Test],
    types: &[Type],
    program: &ResolvedProgram,
    environment: &Environment,
) -> bool {
    let Some((first, rest_types)) = types.split_first() else {
        return matrix.is_empty();
    };
    let Some(first_value) = vector.first() else {
        return false;
    };
    if matches!(first, Type::Array(_)) {
        let element = array_element_type(first);
        let maximum = max_array_items(matrix).max(match first_value {
            Test::Array { items, .. } => items.len(),
            _ => 0,
        });
        let lengths: Vec<usize> = match first_value {
            Test::Array { items, rest: false } => vec![items.len()],
            Test::Array { items, .. } => (items.len()..=maximum + 1).collect(),
            _ => (0..=maximum + 1).collect(),
        };
        for length in lengths {
            let specialized: Vec<Vec<Test>> = matrix
                .iter()
                .filter_map(|row| {
                    let mut specialized = specialize_array(&row[0], length)?;
                    specialized.extend_from_slice(&row[1..]);
                    Some(specialized)
                })
                .collect();
            let mut vector_fields = match first_value {
                Test::Array { items, .. } => {
                    let mut fields = items.clone();
                    fields.extend(
                        std::iter::repeat_with(|| Test::Wildcard).take(length - items.len()),
                    );
                    fields
                }
                _ => vec![Test::Wildcard; length],
            };
            vector_fields.extend_from_slice(&vector[1..]);
            let mut field_types = vec![element.clone(); length];
            field_types.extend_from_slice(rest_types);
            if useful(
                &specialized,
                &vector_fields,
                &field_types,
                program,
                environment,
            ) {
                return true;
            }
        }
        return false;
    }
    match first_value {
        Test::Wildcard => match universe(program, environment, first) {
            Some(constructors) if heads_cover(matrix, &constructors) => {
                constructors.iter().any(|constructor| {
                    let specialized = specialize(matrix, constructor);
                    let arity = constructor.field_types.len();
                    let mut vector_fields = vec![Test::Wildcard; arity];
                    vector_fields.extend_from_slice(&vector[1..]);
                    let mut field_types = constructor.field_types.clone();
                    field_types.extend_from_slice(rest_types);
                    useful(
                        &specialized,
                        &vector_fields,
                        &field_types,
                        program,
                        environment,
                    )
                })
            }
            _ => {
                let defaults = default_matrix(matrix);
                useful(&defaults, &vector[1..], rest_types, program, environment)
            }
        },
        Test::Literal(text) => {
            let specialized: Vec<Vec<Test>> = matrix
                .iter()
                .filter_map(|row| match row.first() {
                    Some(Test::Wildcard) => Some(row[1..].to_vec()),
                    Some(Test::Literal(candidate)) if candidate == text => Some(row[1..].to_vec()),
                    _ => None,
                })
                .collect();
            useful(&specialized, &vector[1..], rest_types, program, environment)
        }
        other => {
            let Some(constructor) = constructor_of(program, environment, other, first) else {
                return false;
            };
            let Some(fields) = fields_of_test(other, &constructor) else {
                return false;
            };
            let specialized = specialize(matrix, &constructor);
            let mut vector_fields = fields;
            vector_fields.extend_from_slice(&vector[1..]);
            let mut field_types = constructor.field_types.clone();
            field_types.extend_from_slice(rest_types);
            useful(
                &specialized,
                &vector_fields,
                &field_types,
                program,
                environment,
            )
        }
    }
}

fn universe(
    program: &ResolvedProgram,
    environment: &Environment,
    value: &Type,
) -> Option<Vec<Constructor>> {
    match value {
        Type::Bool => Some(vec![
            Constructor {
                head: Head::Bool(true),
                name: "true".to_string(),
                field_names: Vec::new(),
                field_types: Vec::new(),
                positional: false,
            },
            Constructor {
                head: Head::Bool(false),
                name: "false".to_string(),
                field_names: Vec::new(),
                field_types: Vec::new(),
                positional: false,
            },
        ]),
        Type::Unit => Some(vec![Constructor {
            head: Head::Unit,
            name: "()".to_string(),
            field_names: Vec::new(),
            field_types: Vec::new(),
            positional: false,
        }]),
        Type::Never => Some(Vec::new()),
        Type::Named {
            definition,
            arguments,
        } => {
            let info = environment.types.get(definition)?;
            let substitution = substitution_for(environment, *definition, arguments);
            match &info.kind {
                TypeKind::Sum(variants) => variants
                    .iter()
                    .map(|variant| sum_constructor(program, *variant, environment, &substitution))
                    .collect(),
                TypeKind::Record(fields) => Some(vec![record_constructor(
                    program,
                    Some(*definition),
                    fields,
                    &substitution,
                )]),
                TypeKind::Brand(inner) => Some(vec![Constructor {
                    head: Head::Brand(*definition),
                    name: definition_name(program, *definition),
                    field_names: Vec::new(),
                    field_types: vec![apply_type(inner, &substitution)],
                    positional: true,
                }]),
                TypeKind::Builtin(_) => None,
            }
        }
        Type::AnonymousRecord(fields) => Some(vec![record_constructor(program, None, fields, &[])]),
        _ => None,
    }
}

fn sum_constructor(
    program: &ResolvedProgram,
    variant: DefinitionId,
    environment: &Environment,
    substitution: &[(TypeParameterId, Type)],
) -> Option<Constructor> {
    let info = environment.variants.get(&variant)?;
    match &info.payload {
        VariantPayloadType::None => Some(Constructor {
            head: Head::Variant(variant),
            name: definition_name(program, variant),
            field_names: Vec::new(),
            field_types: Vec::new(),
            positional: false,
        }),
        VariantPayloadType::Positional(field_type) => Some(Constructor {
            head: Head::Variant(variant),
            name: definition_name(program, variant),
            field_names: Vec::new(),
            field_types: vec![apply_type(field_type, substitution)],
            positional: true,
        }),
        VariantPayloadType::Fields(fields) => Some(Constructor {
            head: Head::Variant(variant),
            name: definition_name(program, variant),
            field_names: fields.iter().map(|(name, _)| name.clone()).collect(),
            field_types: fields
                .iter()
                .map(|(_, value_type)| apply_type(value_type, substitution))
                .collect(),
            positional: false,
        }),
    }
}

fn record_constructor(
    program: &ResolvedProgram,
    definition: Option<DefinitionId>,
    fields: &[(String, Type)],
    substitution: &[(TypeParameterId, Type)],
) -> Constructor {
    Constructor {
        head: Head::Record(definition),
        name: definition.map_or_else(String::new, |definition| {
            definition_name(program, definition)
        }),
        field_names: fields.iter().map(|(name, _)| name.clone()).collect(),
        field_types: fields
            .iter()
            .map(|(_, value_type)| apply_type(value_type, substitution))
            .collect(),
        positional: false,
    }
}

fn constructor_of(
    program: &ResolvedProgram,
    environment: &Environment,
    value: &Test,
    column: &Type,
) -> Option<Constructor> {
    match value {
        Test::Bool(flag) => Some(Constructor {
            head: Head::Bool(*flag),
            name: flag.to_string(),
            field_names: Vec::new(),
            field_types: Vec::new(),
            positional: false,
        }),
        Test::Unit => Some(Constructor {
            head: Head::Unit,
            name: "()".to_string(),
            field_names: Vec::new(),
            field_types: Vec::new(),
            positional: false,
        }),
        Test::Variant { definition, .. } => {
            let substitution = substitution_of_type(environment, column);
            sum_constructor(program, *definition, environment, &substitution)
        }
        Test::Record {
            definition: Some(definition),
            ..
        } => match environment.types.get(definition).map(|info| &info.kind) {
            Some(TypeKind::Record(fields)) => {
                let substitution = substitution_of_type(environment, column);
                Some(record_constructor(
                    program,
                    Some(*definition),
                    fields,
                    &substitution,
                ))
            }
            _ => None,
        },
        Test::Record {
            definition: None, ..
        } => match column {
            Type::AnonymousRecord(fields) => Some(record_constructor(program, None, fields, &[])),
            _ => None,
        },
        Test::Brand { definition, .. } => {
            match environment.types.get(definition).map(|info| &info.kind) {
                Some(TypeKind::Brand(inner)) => Some(Constructor {
                    head: Head::Brand(*definition),
                    name: definition_name(program, *definition),
                    field_names: Vec::new(),
                    field_types: vec![apply_type(
                        inner,
                        &substitution_of_type(environment, column),
                    )],
                    positional: true,
                }),
                _ => None,
            }
        }
        _ => None,
    }
}

fn fields_of_test(value: &Test, constructor: &Constructor) -> Option<Vec<Test>> {
    match value {
        Test::Wildcard => Some(vec![Test::Wildcard; constructor.field_types.len()]),
        Test::Bool(flag) => (constructor.head == Head::Bool(*flag)).then(Vec::new),
        Test::Unit => (constructor.head == Head::Unit).then(Vec::new),
        Test::Variant {
            definition, fields, ..
        } => (constructor.head == Head::Variant(*definition)).then(|| fields.clone()),
        Test::Brand {
            definition, inner, ..
        } => (constructor.head == Head::Brand(*definition)).then(|| vec![inner.as_ref().clone()]),
        Test::Record {
            definition, fields, ..
        } => (constructor.head == Head::Record(*definition)).then(|| {
            constructor
                .field_names
                .iter()
                .map(|name| {
                    fields
                        .iter()
                        .find(|(candidate, _)| candidate == name)
                        .map_or(Test::Wildcard, |(_, test)| test.clone())
                })
                .collect()
        }),
        Test::Literal(_) | Test::Array { .. } => None,
    }
}

fn specialize(matrix: &[Vec<Test>], constructor: &Constructor) -> Vec<Vec<Test>> {
    matrix
        .iter()
        .filter_map(|row| {
            let fields = fields_of_test(row.first()?, constructor)?;
            let mut specialized = fields;
            specialized.extend_from_slice(&row[1..]);
            Some(specialized)
        })
        .collect()
}

fn specialize_array(test: &Test, length: usize) -> Option<Vec<Test>> {
    match test {
        Test::Wildcard => Some(vec![Test::Wildcard; length]),
        Test::Array { items, rest } => {
            if items.len() > length {
                return None;
            }
            if !rest && items.len() != length {
                return None;
            }
            let mut specialized = items.clone();
            specialized
                .extend(std::iter::repeat_with(|| Test::Wildcard).take(length - items.len()));
            Some(specialized)
        }
        _ => None,
    }
}

fn constructor_witness(constructor: &Constructor, fields: Vec<Test>) -> Test {
    let name = constructor.name.clone();
    match &constructor.head {
        Head::Bool(flag) => Test::Bool(*flag),
        Head::Unit => Test::Unit,
        Head::Variant(definition) => Test::Variant {
            definition: *definition,
            name,
            fields,
            field_names: constructor.field_names.clone(),
            positional: constructor.positional,
        },
        Head::Record(definition) => Test::Record {
            definition: *definition,
            name: if constructor.name.is_empty() {
                None
            } else {
                Some(name)
            },
            fields: constructor
                .field_names
                .iter()
                .cloned()
                .zip(fields)
                .collect(),
        },
        Head::Brand(definition) => Test::Brand {
            definition: *definition,
            name,
            inner: Box::new(fields.into_iter().next().unwrap_or(Test::Wildcard)),
        },
    }
}

fn print_test(test: &Test) -> String {
    match test {
        Test::Wildcard => "_".to_string(),
        Test::Bool(true) => "true".to_string(),
        Test::Bool(false) => "false".to_string(),
        Test::Unit => "()".to_string(),
        Test::Literal(text) => text.clone(),
        Test::Variant {
            name,
            fields,
            field_names,
            positional,
            ..
        } => {
            if fields.is_empty() {
                return name.clone();
            }
            if *positional {
                return format!("{name}({})", print_test(&fields[0]));
            }
            print_fields(
                name.clone(),
                field_names
                    .iter()
                    .cloned()
                    .zip(fields.iter().cloned())
                    .collect(),
                true,
            )
        }
        Test::Record { name, fields, .. } => {
            print_fields(name.clone().unwrap_or_default(), fields.clone(), false)
        }
        Test::Brand { name, inner, .. } => format!("{name}({})", print_test(inner)),
        Test::Array { items, rest } => {
            let mut parts: Vec<String> = items.iter().map(print_test).collect();
            if *rest {
                parts.push("...".to_string());
            }
            format!("[{}]", parts.join(", "))
        }
    }
}

fn print_fields(name: String, fields: Vec<(String, Test)>, named: bool) -> String {
    let visible: Vec<String> = fields
        .iter()
        .filter(|(_, value)| !matches!(value, Test::Wildcard))
        .map(|(field, value)| format!("{field}: {}", print_test(value)))
        .collect();
    let mut parts = visible;
    parts.push("...".to_string());
    let body = format!("{{ {} }}", parts.join(", "));
    if named {
        format!("{name} {body}")
    } else if name.is_empty() {
        body
    } else {
        format!("{name} {body}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::program::{
        BodyResults, Environment, Reference, TypeInfo, TypeKind, VariantInfo,
    };
    use crate::check::types::Type;
    use crate::project::{ModuleOrigin, ModulePath};
    use crate::resolve::{
        Definition, DefinitionId, DefinitionKind, FileRole, ItemIndex, ModuleId, ModuleInfo,
        ParsedFile, ResolvedProgram, Scope,
    };
    use crate::source::{FileId, SourceMap};
    use crate::span::Span;
    use crate::syntax::ast::{
        ArrayRest, Block, Expression, ExpressionKind, FieldPattern, File, FunctionDeclaration,
        Identifier, MatchArm, NodeId, Pattern, PatternKind, PatternPayload, QualifiedName,
        ReturnStatement, Statement, TypeExpression, TypeExpressionKind,
    };
    use std::collections::HashMap;

    fn span() -> Span {
        Span::new(FileId(0), 0, 0)
    }

    fn identifier(name: &str) -> Identifier {
        Identifier {
            name: name.to_string(),
            span: span(),
        }
    }

    fn type_expression(name: &str) -> TypeExpression {
        TypeExpression {
            kind: TypeExpressionKind::Named {
                name: identifier(name),
                arguments: Vec::new(),
            },
            span: span(),
        }
    }

    fn definition(id: u32, name: &str, kind: DefinitionKind) -> Definition {
        Definition {
            id: DefinitionId(id),
            name: name.to_string(),
            module: ModuleId(0),
            kind,
            span: None,
        }
    }

    fn program(definitions: Vec<Definition>, body: Block) -> ResolvedProgram {
        let item = Item::Function(FunctionDeclaration {
            id: NodeId(0),
            name: QualifiedName {
                namespace: None,
                name: identifier("main"),
                span: span(),
            },
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            needs: None,
            result: type_expression("Unit"),
            body: Some(body),
            span: span(),
        });
        let ast = File {
            id: FileId(0),
            items: vec![item],
            span: span(),
        };
        ResolvedProgram {
            sources: SourceMap::default(),
            entry: crate::project::EntryModule::Standalone,
            files: vec![ParsedFile {
                id: FileId(0),
                module: ModuleId(0),
                role: FileRole::Code,
                ast,
                scope: Scope::default(),
            }],
            modules: vec![ModuleInfo {
                id: ModuleId(0),
                path: ModulePath(String::new()),
                origin: ModuleOrigin::Standalone,
                layer: None,
                files: vec![FileId(0)],
                exports: Vec::new(),
            }],
            definitions,
            namespaces: HashMap::new(),
            main: DefinitionId(0),
            node_count: 0,
        }
    }

    fn wildcard(id: u32) -> Pattern {
        Pattern {
            id: NodeId(id),
            kind: PatternKind::Wildcard,
            span: span(),
        }
    }

    fn boolean(id: u32, value: bool) -> Pattern {
        Pattern {
            id: NodeId(id),
            kind: PatternKind::Boolean(value),
            span: span(),
        }
    }

    fn integer(id: u32, text: &str) -> Pattern {
        Pattern {
            id: NodeId(id),
            kind: PatternKind::Integer(text.to_string()),
            span: span(),
        }
    }

    fn array(id: u32, items: Vec<Pattern>, rest: bool) -> Pattern {
        Pattern {
            id: NodeId(id),
            kind: PatternKind::Array {
                items,
                rest: rest.then_some(ArrayRest::Ignore),
            },
            span: span(),
        }
    }

    fn constructor(id: u32, name: &str, payload: PatternPayload) -> Pattern {
        Pattern {
            id: NodeId(id),
            kind: PatternKind::Constructor {
                name: identifier(name),
                payload,
            },
            span: span(),
        }
    }

    fn record_fields(fields: Vec<(&str, Pattern)>) -> PatternPayload {
        PatternPayload::Fields {
            fields: fields
                .into_iter()
                .map(|(name, pattern)| FieldPattern {
                    name: identifier(name),
                    pattern,
                })
                .collect(),
            rest: false,
        }
    }

    fn empty_expression(id: u32) -> Expression {
        Expression {
            id: NodeId(id),
            kind: ExpressionKind::Unit,
            span: span(),
        }
    }

    fn run(
        definitions: Vec<Definition>,
        environment: Environment,
        scrutinee_types: Vec<Type>,
        arms: Vec<(Vec<Pattern>, Option<Expression>)>,
        references: Vec<(NodeId, DefinitionId)>,
    ) -> Vec<String> {
        let mut results = BodyResults::default();
        let mut scrutinees = Vec::new();
        for (index, value_type) in scrutinee_types.iter().enumerate() {
            let id = NodeId(index as u32 + 1);
            results.types.insert(id, value_type.clone());
            scrutinees.push(Expression {
                id,
                kind: ExpressionKind::Name(identifier("value")),
                span: span(),
            });
        }
        for (id, source) in references {
            results.references.insert(id, Reference::Definition(source));
        }
        let arms: Vec<MatchArm> = arms
            .into_iter()
            .enumerate()
            .map(|(index, (patterns, guard))| MatchArm {
                id: NodeId(100 + index as u32),
                patterns,
                guard,
                body: Body::Expression(Box::new(empty_expression(200 + index as u32))),
                span: span(),
            })
            .collect();
        let match_expression = Expression {
            id: NodeId(500),
            kind: ExpressionKind::Match { scrutinees, arms },
            span: span(),
        };
        let body = Block {
            id: NodeId(600),
            statements: vec![Statement::Return(ReturnStatement {
                id: NodeId(601),
                value: match_expression,
                span: span(),
            })],
            span: span(),
        };
        let program = program(definitions, body);
        check_matches(&program, &environment, &results)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    }

    fn plan_setup() -> (Vec<Definition>, Environment) {
        let definitions = vec![
            definition(
                0,
                "Plan",
                DefinitionKind::Type(ItemIndex {
                    file: FileId(0),
                    index: 0,
                }),
            ),
            definition(
                1,
                "Free",
                DefinitionKind::Variant {
                    parent: DefinitionId(0),
                    index: 0,
                },
            ),
            definition(
                2,
                "Team",
                DefinitionKind::Variant {
                    parent: DefinitionId(0),
                    index: 1,
                },
            ),
        ];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Sum(vec![DefinitionId(1), DefinitionId(2)]),
            },
        );
        environment.variants.insert(
            DefinitionId(1),
            VariantInfo {
                parent: DefinitionId(0),
                index: 0,
                payload: crate::check::program::VariantPayloadType::None,
            },
        );
        environment.variants.insert(
            DefinitionId(2),
            VariantInfo {
                parent: DefinitionId(0),
                index: 1,
                payload: crate::check::program::VariantPayloadType::Fields(vec![(
                    "seats".to_string(),
                    Type::Int,
                )]),
            },
        );
        (definitions, environment)
    }

    fn plan_type() -> Type {
        Type::Named {
            definition: DefinitionId(0),
            arguments: Vec::new(),
        }
    }

    #[test]
    fn reports_the_missing_sum_variant() {
        let (definitions, environment) = plan_setup();
        let found = run(
            definitions,
            environment,
            vec![plan_type()],
            vec![(vec![constructor(10, "Free", PatternPayload::None)], None)],
            vec![(NodeId(10), DefinitionId(1))],
        );
        assert_eq!(
            found,
            vec!["non-exhaustive match: `Team { ... }` is not covered".to_string()]
        );
    }

    #[test]
    fn accepts_all_sum_variants() {
        let (definitions, environment) = plan_setup();
        let found = run(
            definitions,
            environment,
            vec![plan_type()],
            vec![
                (vec![constructor(10, "Free", PatternPayload::None)], None),
                (
                    vec![constructor(
                        11,
                        "Team",
                        record_fields(vec![("seats", wildcard(12))]),
                    )],
                    None,
                ),
            ],
            vec![(NodeId(10), DefinitionId(1)), (NodeId(11), DefinitionId(2))],
        );
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn reports_a_guarded_arm_as_not_covering() {
        let (definitions, environment) = plan_setup();
        let found = run(
            definitions,
            environment,
            vec![plan_type()],
            vec![
                (
                    vec![constructor(10, "Free", PatternPayload::None)],
                    Some(empty_expression(20)),
                ),
                (
                    vec![constructor(
                        11,
                        "Team",
                        record_fields(vec![("seats", wildcard(12))]),
                    )],
                    Some(empty_expression(21)),
                ),
            ],
            vec![(NodeId(10), DefinitionId(1)), (NodeId(11), DefinitionId(2))],
        );
        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with("non-exhaustive match: `"));
    }

    #[test]
    fn reports_a_decimal_arm_equal_to_an_earlier_one() {
        let found = run(
            Vec::new(),
            Environment::default(),
            vec![Type::Decimal],
            vec![
                (
                    vec![Pattern {
                        id: NodeId(10),
                        kind: PatternKind::Decimal("1.0".to_string()),
                        span: span(),
                    }],
                    None,
                ),
                (
                    vec![Pattern {
                        id: NodeId(11),
                        kind: PatternKind::Decimal("1.00".to_string()),
                        span: span(),
                    }],
                    None,
                ),
            ],
            Vec::new(),
        );
        assert!(found.contains(&"this arm can never match; the arms above cover it".to_string()));
    }

    #[test]
    fn reports_the_missing_bool_value() {
        let found = run(
            Vec::new(),
            Environment::default(),
            vec![Type::Bool],
            vec![(vec![boolean(10, true)], None)],
            Vec::new(),
        );
        assert_eq!(
            found,
            vec!["non-exhaustive match: `false` is not covered".to_string()]
        );
    }

    #[test]
    fn literals_do_not_cover_an_int_match() {
        let found = run(
            Vec::new(),
            Environment::default(),
            vec![Type::Int],
            vec![(vec![integer(10, "0")], None)],
            Vec::new(),
        );
        assert_eq!(
            found,
            vec!["non-exhaustive match: `_` is not covered".to_string()]
        );
    }

    #[test]
    fn reports_the_missing_values_of_two_scrutinees() {
        let found = run(
            Vec::new(),
            Environment::default(),
            vec![Type::Bool, Type::Int],
            vec![(vec![boolean(10, true), wildcard(11)], None)],
            Vec::new(),
        );
        assert_eq!(
            found,
            vec!["non-exhaustive match: `false, _` is not covered".to_string()]
        );
    }

    #[test]
    fn accepts_a_complete_pair_of_scrutinees() {
        let found = run(
            Vec::new(),
            Environment::default(),
            vec![Type::Bool, Type::Int],
            vec![
                (vec![boolean(10, true), wildcard(11)], None),
                (vec![boolean(12, false), wildcard(13)], None),
            ],
            Vec::new(),
        );
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn reports_the_missing_array_length() {
        let found = run(
            Vec::new(),
            Environment::default(),
            vec![Type::Array(Box::new(Type::Int))],
            vec![
                (vec![array(10, Vec::new(), false)], None),
                (vec![array(11, vec![wildcard(12)], false)], None),
            ],
            Vec::new(),
        );
        assert_eq!(
            found,
            vec!["non-exhaustive match: `[_, _, ...]` is not covered".to_string()]
        );
    }

    #[test]
    fn accepts_an_array_with_a_rest() {
        let found = run(
            Vec::new(),
            Environment::default(),
            vec![Type::Array(Box::new(Type::Int))],
            vec![
                (vec![array(10, Vec::new(), false)], None),
                (vec![array(11, vec![wildcard(12)], true)], None),
            ],
            Vec::new(),
        );
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn accepts_a_record_pattern_with_a_rest() {
        let definitions = vec![definition(
            0,
            "Invoice",
            DefinitionKind::Type(ItemIndex {
                file: FileId(0),
                index: 0,
            }),
        )];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Record(vec![
                    ("id".to_string(), Type::Int),
                    ("total".to_string(), Type::Decimal),
                ]),
            },
        );
        let pattern = constructor(
            10,
            "Invoice",
            PatternPayload::Fields {
                fields: Vec::new(),
                rest: true,
            },
        );
        let found = run(
            definitions,
            environment,
            vec![Type::Named {
                definition: DefinitionId(0),
                arguments: Vec::new(),
            }],
            vec![(vec![pattern], None)],
            vec![(NodeId(10), DefinitionId(0))],
        );
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn reports_a_missing_reference_field_value() {
        let found = run(
            Vec::new(),
            Environment::default(),
            vec![Type::AnonymousRecord(vec![
                ("a".to_string(), Type::Bool),
                ("b".to_string(), Type::Int),
            ])],
            vec![(
                vec![Pattern {
                    id: NodeId(10),
                    kind: PatternKind::AnonymousRecord {
                        fields: vec![FieldPattern {
                            name: identifier("a"),
                            pattern: boolean(11, true),
                        }],
                        rest: true,
                    },
                    span: span(),
                }],
                None,
            )],
            Vec::new(),
        );
        assert_eq!(
            found,
            vec!["non-exhaustive match: `{ a: false, ... }` is not covered".to_string()]
        );
    }

    #[test]
    fn reports_a_missing_branded_value() {
        let definitions = vec![definition(
            0,
            "InvoiceId",
            DefinitionKind::Type(ItemIndex {
                file: FileId(0),
                index: 0,
            }),
        )];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Brand(Type::String),
            },
        );
        let pattern = constructor(
            10,
            "InvoiceId",
            PatternPayload::Positional(Box::new(integer(11, "0"))),
        );
        let found = run(
            definitions,
            environment,
            vec![Type::Named {
                definition: DefinitionId(0),
                arguments: Vec::new(),
            }],
            vec![(vec![pattern], None)],
            vec![(NodeId(10), DefinitionId(0))],
        );
        assert_eq!(
            found,
            vec!["non-exhaustive match: `InvoiceId(_)` is not covered".to_string()]
        );
    }

    #[test]
    fn accepts_a_wildcard_brand_payload() {
        let definitions = vec![definition(
            0,
            "InvoiceId",
            DefinitionKind::Type(ItemIndex {
                file: FileId(0),
                index: 0,
            }),
        )];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Brand(Type::String),
            },
        );
        let pattern = constructor(
            10,
            "InvoiceId",
            PatternPayload::Positional(Box::new(wildcard(11))),
        );
        let found = run(
            definitions,
            environment,
            vec![Type::Named {
                definition: DefinitionId(0),
                arguments: Vec::new(),
            }],
            vec![(vec![pattern], None)],
            vec![(NodeId(10), DefinitionId(0))],
        );
        assert_eq!(found, Vec::<String>::new());
    }

    fn option_setup() -> (Vec<Definition>, Environment) {
        let definitions = vec![
            definition(
                0,
                "Option",
                DefinitionKind::Type(ItemIndex {
                    file: FileId(0),
                    index: 0,
                }),
            ),
            definition(
                1,
                "Some",
                DefinitionKind::Variant {
                    parent: DefinitionId(0),
                    index: 0,
                },
            ),
            definition(
                2,
                "None",
                DefinitionKind::Variant {
                    parent: DefinitionId(0),
                    index: 1,
                },
            ),
        ];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: vec![crate::check::types::TypeParameterId(0)],
                kind: TypeKind::Sum(vec![DefinitionId(1), DefinitionId(2)]),
            },
        );
        environment.variants.insert(
            DefinitionId(1),
            VariantInfo {
                parent: DefinitionId(0),
                index: 0,
                payload: crate::check::program::VariantPayloadType::Positional(Type::Parameter(
                    crate::check::types::TypeParameterId(0),
                )),
            },
        );
        environment.variants.insert(
            DefinitionId(2),
            VariantInfo {
                parent: DefinitionId(0),
                index: 1,
                payload: crate::check::program::VariantPayloadType::None,
            },
        );
        (definitions, environment)
    }

    fn option_of_bool() -> Type {
        Type::Named {
            definition: DefinitionId(0),
            arguments: vec![crate::check::types::TypeArgument::Type(Type::Bool)],
        }
    }

    #[test]
    fn substitutes_type_arguments_in_variant_payloads() {
        let (definitions, environment) = option_setup();
        let found = run(
            definitions,
            environment,
            vec![option_of_bool()],
            vec![
                (
                    vec![constructor(
                        10,
                        "Some",
                        PatternPayload::Positional(Box::new(boolean(11, true))),
                    )],
                    None,
                ),
                (
                    vec![constructor(
                        12,
                        "Some",
                        PatternPayload::Positional(Box::new(boolean(13, false))),
                    )],
                    None,
                ),
                (vec![constructor(14, "None", PatternPayload::None)], None),
            ],
            vec![
                (NodeId(10), DefinitionId(1)),
                (NodeId(12), DefinitionId(1)),
                (NodeId(14), DefinitionId(2)),
            ],
        );
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn reports_a_missing_generic_payload_value() {
        let (definitions, environment) = option_setup();
        let found = run(
            definitions,
            environment,
            vec![option_of_bool()],
            vec![
                (
                    vec![constructor(
                        10,
                        "Some",
                        PatternPayload::Positional(Box::new(boolean(11, true))),
                    )],
                    None,
                ),
                (vec![constructor(14, "None", PatternPayload::None)], None),
            ],
            vec![(NodeId(10), DefinitionId(1)), (NodeId(14), DefinitionId(2))],
        );
        assert_eq!(
            found,
            vec!["non-exhaustive match: `Some(false)` is not covered".to_string()]
        );
    }

    fn chain_setup() -> (Vec<Definition>, Environment) {
        let definitions = vec![
            definition(
                0,
                "Chain",
                DefinitionKind::Type(ItemIndex {
                    file: FileId(0),
                    index: 0,
                }),
            ),
            definition(
                1,
                "End",
                DefinitionKind::Variant {
                    parent: DefinitionId(0),
                    index: 0,
                },
            ),
            definition(
                2,
                "Link",
                DefinitionKind::Variant {
                    parent: DefinitionId(0),
                    index: 1,
                },
            ),
        ];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Sum(vec![DefinitionId(1), DefinitionId(2)]),
            },
        );
        environment.variants.insert(
            DefinitionId(1),
            VariantInfo {
                parent: DefinitionId(0),
                index: 0,
                payload: VariantPayloadType::None,
            },
        );
        environment.variants.insert(
            DefinitionId(2),
            VariantInfo {
                parent: DefinitionId(0),
                index: 1,
                payload: VariantPayloadType::Positional(Type::Named {
                    definition: DefinitionId(0),
                    arguments: Vec::new(),
                }),
            },
        );
        (definitions, environment)
    }

    fn chain_type() -> Type {
        Type::Named {
            definition: DefinitionId(0),
            arguments: Vec::new(),
        }
    }

    #[test]
    fn accepts_every_constructor_of_a_recursive_type() {
        let (definitions, environment) = chain_setup();
        let found = run(
            definitions,
            environment,
            vec![chain_type()],
            vec![
                (vec![constructor(10, "End", PatternPayload::None)], None),
                (
                    vec![constructor(
                        11,
                        "Link",
                        PatternPayload::Positional(Box::new(wildcard(12))),
                    )],
                    None,
                ),
            ],
            vec![(NodeId(10), DefinitionId(1)), (NodeId(11), DefinitionId(2))],
        );
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn reports_a_wildcard_payload_for_a_missing_constructor() {
        let (definitions, environment) = option_setup();
        let found = run(
            definitions,
            environment,
            vec![option_of_bool()],
            vec![(vec![constructor(10, "None", PatternPayload::None)], None)],
            vec![(NodeId(10), DefinitionId(2))],
        );
        assert_eq!(
            found,
            vec!["non-exhaustive match: `Some(_)` is not covered".to_string()]
        );
    }

    #[test]
    fn ignores_unconstrained_record_fields_in_a_witness() {
        let defs = vec![
            definition(
                0,
                "Flags",
                DefinitionKind::Type(ItemIndex {
                    file: FileId(0),
                    index: 0,
                }),
            ),
            definition(
                1,
                "Some",
                DefinitionKind::Variant {
                    parent: DefinitionId(2),
                    index: 0,
                },
            ),
            definition(
                2,
                "Option",
                DefinitionKind::Type(ItemIndex {
                    file: FileId(0),
                    index: 1,
                }),
            ),
            definition(
                3,
                "None",
                DefinitionKind::Variant {
                    parent: DefinitionId(2),
                    index: 1,
                },
            ),
        ];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Record(vec![
                    ("a".to_string(), Type::Bool),
                    (
                        "b".to_string(),
                        Type::Named {
                            definition: DefinitionId(2),
                            arguments: vec![crate::check::types::TypeArgument::Type(Type::Bool)],
                        },
                    ),
                ]),
            },
        );
        environment.types.insert(
            DefinitionId(2),
            TypeInfo {
                type_parameters: vec![crate::check::types::TypeParameterId(0)],
                kind: TypeKind::Sum(vec![DefinitionId(1), DefinitionId(3)]),
            },
        );
        environment.variants.insert(
            DefinitionId(1),
            VariantInfo {
                parent: DefinitionId(2),
                index: 0,
                payload: VariantPayloadType::Positional(Type::Parameter(
                    crate::check::types::TypeParameterId(0),
                )),
            },
        );
        environment.variants.insert(
            DefinitionId(3),
            VariantInfo {
                parent: DefinitionId(2),
                index: 1,
                payload: VariantPayloadType::None,
            },
        );
        let pattern = constructor(
            10,
            "Flags",
            PatternPayload::Fields {
                fields: vec![FieldPattern {
                    name: identifier("b"),
                    pattern: constructor(
                        11,
                        "Some",
                        PatternPayload::Positional(Box::new(wildcard(12))),
                    ),
                }],
                rest: true,
            },
        );
        let found = run(
            defs,
            environment,
            vec![Type::Named {
                definition: DefinitionId(0),
                arguments: Vec::new(),
            }],
            vec![(vec![pattern], None)],
            vec![(NodeId(10), DefinitionId(0)), (NodeId(11), DefinitionId(1))],
        );
        assert_eq!(
            found,
            vec!["non-exhaustive match: `Flags { b: None, ... }` is not covered".to_string()]
        );
    }

    #[test]
    fn accepts_an_anonymous_record_pattern_for_a_named_record() {
        let defs = vec![definition(
            0,
            "Invoice",
            DefinitionKind::Type(ItemIndex {
                file: FileId(0),
                index: 0,
            }),
        )];
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Record(vec![
                    ("id".to_string(), Type::String),
                    ("total".to_string(), Type::Int),
                ]),
            },
        );
        let pattern = Pattern {
            id: NodeId(10),
            kind: PatternKind::AnonymousRecord {
                fields: vec![FieldPattern {
                    name: identifier("total"),
                    pattern: Pattern {
                        id: NodeId(11),
                        kind: PatternKind::Binding(identifier("total")),
                        span: span(),
                    },
                }],
                rest: true,
            },
            span: span(),
        };
        let found = run(
            defs,
            environment,
            vec![Type::Named {
                definition: DefinitionId(0),
                arguments: Vec::new(),
            }],
            vec![(vec![pattern], None)],
            Vec::new(),
        );
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn accepts_a_record_with_many_unconstrained_bool_fields() {
        let definitions = vec![definition(
            0,
            "Flags",
            DefinitionKind::Type(ItemIndex {
                file: FileId(0),
                index: 0,
            }),
        )];
        let field_names: Vec<String> = (0..40).map(|index| format!("f{index}")).collect();
        let mut environment = Environment::default();
        environment.types.insert(
            DefinitionId(0),
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Record(
                    field_names
                        .iter()
                        .map(|name| (name.clone(), Type::Bool))
                        .collect(),
                ),
            },
        );
        let flags = constructor(
            10,
            "Flags",
            PatternPayload::Fields {
                fields: vec![FieldPattern {
                    name: identifier("f0"),
                    pattern: boolean(11, true),
                }],
                rest: true,
            },
        );
        let found = run(
            definitions,
            environment,
            vec![Type::Named {
                definition: DefinitionId(0),
                arguments: Vec::new(),
            }],
            vec![(vec![flags], None), (vec![wildcard(12)], None)],
            vec![(NodeId(10), DefinitionId(0))],
        );
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn reports_an_arm_that_can_never_match() {
        let found = run(
            Vec::new(),
            Environment::default(),
            vec![Type::Bool],
            vec![(vec![wildcard(10)], None), (vec![boolean(11, true)], None)],
            Vec::new(),
        );
        assert_eq!(
            found,
            vec!["this arm can never match; the arms above cover it".to_string()]
        );
    }

    #[test]
    fn accepts_an_arm_that_matches_after_a_guarded_arm() {
        let found = run(
            Vec::new(),
            Environment::default(),
            vec![Type::Bool],
            vec![
                (vec![boolean(10, true)], Some(empty_expression(20))),
                (vec![boolean(11, true)], None),
                (vec![boolean(12, false)], None),
            ],
            Vec::new(),
        );
        assert_eq!(found, Vec::<String>::new());
    }
}
