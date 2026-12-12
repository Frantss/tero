use std::collections::HashSet;

use crate::check::program::{Environment, TypeKind, VariantPayloadType};
use crate::check::types::{EffectInstance, EffectSet, Type, TypeArgument, TypeParameterId};
use crate::resolve::{DefinitionId, ResolvedProgram};

pub(crate) fn instances_equal(first: &EffectInstance, second: &EffectInstance) -> bool {
    first.effect == second.effect && arguments_equal(&first.arguments, &second.arguments)
}

pub(crate) fn effect_sets_equal(first: &EffectSet, second: &EffectSet) -> bool {
    first.variables.len() == second.variables.len()
        && first.instances.len() == second.instances.len()
        && first
            .variables
            .iter()
            .all(|variable| second.variables.contains(variable))
        && first.instances.iter().all(|instance| {
            second
                .instances
                .iter()
                .any(|other| instances_equal(instance, other))
        })
}

pub(crate) fn arguments_equal(first: &[TypeArgument], second: &[TypeArgument]) -> bool {
    first.len() == second.len() && first.iter().zip(second).all(|(a, b)| argument_equal(a, b))
}

pub(crate) fn effects_include(superset: &EffectSet, subset: &EffectSet) -> bool {
    superset.variables.is_empty()
        && subset.variables.is_empty()
        && subset.instances.iter().all(|instance| {
            superset
                .instances
                .iter()
                .any(|other| instances_equal(other, instance))
        })
}

pub(crate) fn arguments_include(candidate: &[TypeArgument], available: &[TypeArgument]) -> bool {
    candidate.len() == available.len()
        && candidate
            .iter()
            .zip(available)
            .all(|(candidate, available)| match (candidate, available) {
                (TypeArgument::Effects(candidate), TypeArgument::Effects(available)) => {
                    effects_include(available, candidate)
                }
                _ => argument_equal(candidate, available),
            })
}

pub(crate) fn type_argument_count_message(
    effect: Option<&str>,
    expected: usize,
    found: usize,
) -> String {
    let arguments = match expected {
        0 => "no type arguments".to_string(),
        1 => "1 type argument".to_string(),
        count => format!("{count} type arguments"),
    };
    match effect {
        Some(name) => format!("`{name}` takes {arguments}, found {found}"),
        None => format!("this effect takes {arguments}, found {found}"),
    }
}

fn argument_equal(first: &TypeArgument, second: &TypeArgument) -> bool {
    match (first, second) {
        (TypeArgument::Type(a), TypeArgument::Type(b)) => types_equal(a, b),
        (TypeArgument::Effects(a), TypeArgument::Effects(b)) => effect_sets_equal(a, b),
        _ => false,
    }
}

pub(crate) fn types_equal(first: &Type, second: &Type) -> bool {
    match (first, second) {
        (
            Type::Named {
                definition: first_definition,
                arguments: first_arguments,
            },
            Type::Named {
                definition: second_definition,
                arguments: second_arguments,
            },
        ) => {
            first_definition == second_definition
                && arguments_equal(first_arguments, second_arguments)
        }
        (Type::NonZero(first), Type::NonZero(second)) => types_equal(first, second),
        (Type::Array(first), Type::Array(second)) => types_equal(first, second),
        (Type::Set(first), Type::Set(second)) => types_equal(first, second),
        (Type::Map(first_key, first_value), Type::Map(second_key, second_value)) => {
            types_equal(first_key, second_key) && types_equal(first_value, second_value)
        }
        (Type::AnonymousRecord(first), Type::AnonymousRecord(second)) => {
            first.len() == second.len()
                && first.iter().all(|(name, value)| {
                    second.iter().any(|(other_name, other_value)| {
                        name == other_name && types_equal(value, other_value)
                    })
                })
        }
        (Type::Function(first), Type::Function(second)) => {
            types_list_equal(&first.parameters, &second.parameters)
                && effect_sets_equal(&first.effects, &second.effects)
                && types_equal(&first.result, &second.result)
        }
        _ => first == second,
    }
}

fn types_list_equal(first: &[Type], second: &[Type]) -> bool {
    first.len() == second.len() && first.iter().zip(second).all(|(a, b)| types_equal(a, b))
}

fn is_named_library_effect(
    program: &ResolvedProgram,
    definition: DefinitionId,
    name: &str,
) -> bool {
    program.definition(definition).name == name && program.is_library(definition)
}

pub(crate) fn is_fail(program: &ResolvedProgram, definition: DefinitionId) -> bool {
    is_named_library_effect(program, definition, "Fail")
}

pub(crate) fn is_task(program: &ResolvedProgram, definition: DefinitionId) -> bool {
    is_named_library_effect(program, definition, "Task")
}

pub(crate) fn is_spawn(program: &ResolvedProgram, definition: DefinitionId) -> bool {
    is_named_library_effect(program, definition, "Spawn")
}

pub(crate) fn has_fail(set: &EffectSet, program: &ResolvedProgram) -> bool {
    set.instances
        .iter()
        .any(|instance| is_fail(program, instance.effect))
}

fn is_fail_never(program: &ResolvedProgram, instance: &EffectInstance) -> bool {
    is_fail(program, instance.effect)
        && matches!(
            instance.arguments.as_slice(),
            [TypeArgument::Type(Type::Never)]
        )
}

pub(crate) fn remove_fail_never(set: &EffectSet, program: &ResolvedProgram) -> EffectSet {
    EffectSet {
        instances: set
            .instances
            .iter()
            .filter(|instance| !is_fail_never(program, instance))
            .cloned()
            .collect(),
        variables: set.variables.clone(),
    }
}

pub(crate) fn dedupe(set: &EffectSet) -> EffectSet {
    let mut instances: Vec<EffectInstance> = Vec::new();
    for instance in &set.instances {
        if !instances
            .iter()
            .any(|other| instances_equal(other, instance))
        {
            instances.push(instance.clone());
        }
    }
    let mut variables = Vec::new();
    for variable in &set.variables {
        if !variables.contains(variable) {
            variables.push(*variable);
        }
    }
    EffectSet {
        instances,
        variables,
    }
}

pub(crate) fn type_has_variable(value: &Type) -> bool {
    match value {
        Type::Variable(_) => true,
        Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => type_has_variable(inner),
        Type::Map(key, map_value) => type_has_variable(key) || type_has_variable(map_value),
        Type::AnonymousRecord(fields) => fields.iter().any(|(_, field)| type_has_variable(field)),
        Type::Named { arguments, .. } => arguments.iter().any(argument_has_variable),
        Type::Function(function) => {
            function.parameters.iter().any(type_has_variable)
                || set_has_variable(&function.effects)
                || type_has_variable(&function.result)
        }
        _ => false,
    }
}

fn argument_has_variable(argument: &TypeArgument) -> bool {
    match argument {
        TypeArgument::Type(value) => type_has_variable(value),
        TypeArgument::Effects(set) => set_has_variable(set),
    }
}

pub(crate) fn set_has_variable(set: &EffectSet) -> bool {
    !set.variables.is_empty()
        || set
            .instances
            .iter()
            .any(|instance| instance.arguments.iter().any(argument_has_variable))
}

pub(crate) fn arguments_determined(arguments: &[TypeArgument]) -> bool {
    !arguments.iter().any(argument_has_variable)
}

pub(crate) fn substitute_effects(
    set: &EffectSet,
    substitution: &[(TypeParameterId, TypeArgument)],
) -> EffectSet {
    let mut result = EffectSet::default();
    for instance in &set.instances {
        result
            .instances
            .push(substitute_instance(instance, substitution));
    }
    for variable in &set.variables {
        match variable {
            crate::check::types::EffectVariable::Parameter(parameter) => {
                match substitution
                    .iter()
                    .find(|(id, _)| id == parameter)
                    .map(|(_, argument)| argument)
                {
                    Some(TypeArgument::Effects(replacement)) => {
                        result
                            .instances
                            .extend(replacement.instances.iter().cloned());
                        result
                            .variables
                            .extend(replacement.variables.iter().copied());
                    }
                    Some(TypeArgument::Type(_)) => result.variables.push(*variable),
                    None => result.variables.push(*variable),
                }
            }
            crate::check::types::EffectVariable::Inference(_) => result.variables.push(*variable),
        }
    }
    result
}

pub(crate) fn substitute_instance(
    instance: &EffectInstance,
    substitution: &[(TypeParameterId, TypeArgument)],
) -> EffectInstance {
    EffectInstance {
        effect: instance.effect,
        arguments: instance
            .arguments
            .iter()
            .map(|argument| substitute_argument(argument, substitution))
            .collect(),
    }
}

pub(crate) fn substitute_argument(
    argument: &TypeArgument,
    substitution: &[(TypeParameterId, TypeArgument)],
) -> TypeArgument {
    match argument {
        TypeArgument::Type(Type::Parameter(parameter)) => substitution
            .iter()
            .find(|(id, _)| id == parameter)
            .map(|(_, replacement)| replacement.clone())
            .unwrap_or_else(|| argument.clone()),
        TypeArgument::Type(value) => TypeArgument::Type(substitute_type(value, substitution)),
        TypeArgument::Effects(set) => TypeArgument::Effects(substitute_effects(set, substitution)),
    }
}

pub(crate) fn substitute_type(
    value: &Type,
    substitution: &[(TypeParameterId, TypeArgument)],
) -> Type {
    match value {
        Type::Parameter(parameter) => match substitution
            .iter()
            .find(|(id, _)| id == parameter)
            .map(|(_, argument)| argument)
        {
            Some(TypeArgument::Type(replacement)) => replacement.clone(),
            _ => value.clone(),
        },
        Type::NonZero(inner) => Type::NonZero(Box::new(substitute_type(inner, substitution))),
        Type::Array(inner) => Type::Array(Box::new(substitute_type(inner, substitution))),
        Type::Set(inner) => Type::Set(Box::new(substitute_type(inner, substitution))),
        Type::Map(key, map_value) => Type::Map(
            Box::new(substitute_type(key, substitution)),
            Box::new(substitute_type(map_value, substitution)),
        ),
        Type::AnonymousRecord(fields) => Type::AnonymousRecord(
            fields
                .iter()
                .map(|(name, field)| (name.clone(), substitute_type(field, substitution)))
                .collect(),
        ),
        Type::Named {
            definition,
            arguments,
        } => Type::Named {
            definition: *definition,
            arguments: arguments
                .iter()
                .map(|argument| substitute_argument(argument, substitution))
                .collect(),
        },
        Type::Function(function) => Type::Function(Box::new(crate::check::types::FunctionType {
            parameters: function
                .parameters
                .iter()
                .map(|parameter| substitute_type(parameter, substitution))
                .collect(),
            effects: substitute_effects(&function.effects, substitution),
            result: substitute_type(&function.result, substitution),
        })),
        _ => value.clone(),
    }
}

pub(crate) fn contains_function(environment: &Environment, value: &Type) -> bool {
    let mut visited = HashSet::new();
    type_contains_function(environment, value, &mut visited)
}

fn type_contains_function(
    environment: &Environment,
    value: &Type,
    visited: &mut HashSet<DefinitionId>,
) -> bool {
    match value {
        Type::Function(_) => true,
        Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
            type_contains_function(environment, inner, visited)
        }
        Type::Map(key, map_value) => {
            type_contains_function(environment, key, visited)
                || type_contains_function(environment, map_value, visited)
        }
        Type::AnonymousRecord(fields) => fields
            .iter()
            .any(|(_, field)| type_contains_function(environment, field, visited)),
        Type::Named {
            definition,
            arguments,
        } => {
            if !visited.insert(*definition) {
                return false;
            }
            arguments.iter().any(|argument| match argument {
                TypeArgument::Type(inner) => type_contains_function(environment, inner, visited),
                TypeArgument::Effects(_) => false,
            }) || match environment.types.get(definition).map(|info| &info.kind) {
                Some(TypeKind::Record(fields)) => fields
                    .iter()
                    .any(|(_, field)| type_contains_function(environment, field, visited)),
                Some(TypeKind::Sum(variants)) => variants.iter().any(|variant| {
                    match environment.variants.get(variant).map(|info| &info.payload) {
                        Some(VariantPayloadType::Positional(payload)) => {
                            type_contains_function(environment, payload, visited)
                        }
                        Some(VariantPayloadType::Fields(fields)) => fields
                            .iter()
                            .any(|(_, field)| type_contains_function(environment, field, visited)),
                        _ => false,
                    }
                }),
                Some(TypeKind::Brand(underlying)) => {
                    type_contains_function(environment, underlying, visited)
                }
                _ => false,
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::effects::test_support::{Fixture, function_type, project_module, std_module};
    use crate::check::program::TypeKind;
    use crate::check::types::{EffectSet, EffectVariable, Type, TypeArgument, TypeParameterId};

    struct World {
        fixture: Fixture,
        fail: DefinitionId,
        http: DefinitionId,
        api_error: Type,
    }

    fn world() -> World {
        let mut fixture = Fixture::new("Fail Http Db ApiError DbError Holder Counter");
        let fail = fixture.define_effect("Fail", std_module(), Vec::new());
        let http = fixture.define_effect("Http", std_module(), Vec::new());
        let api_error = fixture.define_sum("ApiError", &[]);
        let _db_error = fixture.define_sum("DbError", &[]);
        World {
            fixture,
            fail,
            http,
            api_error: Type::Named {
                definition: api_error,
                arguments: Vec::new(),
            },
        }
    }

    fn set(instances: Vec<EffectInstance>, variables: Vec<EffectVariable>) -> EffectSet {
        EffectSet {
            instances,
            variables,
        }
    }

    fn instance(definition: DefinitionId, argument: Type) -> EffectInstance {
        EffectInstance {
            effect: definition,
            arguments: vec![TypeArgument::Type(argument)],
        }
    }

    #[test]
    fn effect_lists_compare_as_sets() {
        let mut world = world();
        let database = world.fixture.define_effect("Db", std_module(), Vec::new());
        let first = EffectInstance {
            effect: database,
            arguments: vec![TypeArgument::Effects(set(
                vec![
                    instance(world.fail, world.api_error.clone()),
                    instance(world.http, Type::Unit),
                ],
                Vec::new(),
            ))],
        };
        let second = EffectInstance {
            effect: database,
            arguments: vec![TypeArgument::Effects(set(
                vec![
                    instance(world.http, Type::Unit),
                    instance(world.fail, world.api_error.clone()),
                ],
                Vec::new(),
            ))],
        };
        assert!(instances_equal(&first, &second));
    }

    #[test]
    fn fail_never_is_dropped_from_a_requirement() {
        let world = world();
        let needs = set(
            vec![
                instance(world.fail, Type::Never),
                instance(world.http, Type::Unit),
            ],
            Vec::new(),
        );
        let removed = remove_fail_never(&needs, &world.fixture.program);
        assert_eq!(removed.instances.len(), 1);
        assert_eq!(removed.instances[0].effect, world.http);
    }

    #[test]
    fn fail_of_never_inside_another_argument_stays() {
        let world = world();
        let array = Type::Array(Box::new(Type::Never));
        let needs = set(vec![instance(world.fail, array.clone())], Vec::new());
        let removed = remove_fail_never(&needs, &world.fixture.program);
        assert_eq!(removed.instances.len(), 1);
        assert_eq!(removed.instances[0].arguments[0], TypeArgument::Type(array));
    }

    #[test]
    fn substitution_replaces_type_arguments() {
        let world = world();
        let parameter = TypeParameterId(3);
        let needs = set(
            vec![instance(world.fail, Type::Parameter(parameter))],
            Vec::new(),
        );
        let substituted = substitute_effects(
            &needs,
            &[(parameter, TypeArgument::Type(world.api_error.clone()))],
        );
        assert_eq!(substituted.instances.len(), 1);
        assert_eq!(
            substituted.instances[0].arguments[0],
            TypeArgument::Type(world.api_error.clone())
        );
    }

    #[test]
    fn substitution_replaces_an_effect_variable_with_a_list() {
        let world = world();
        let parameter = TypeParameterId(4);
        let needs = set(Vec::new(), vec![EffectVariable::Parameter(parameter)]);
        let substituted = substitute_effects(
            &needs,
            &[(
                parameter,
                TypeArgument::Effects(set(vec![instance(world.http, Type::Unit)], Vec::new())),
            )],
        );
        assert_eq!(substituted.instances.len(), 1);
        assert_eq!(substituted.instances[0].effect, world.http);
        assert!(substituted.variables.is_empty());
    }

    #[test]
    fn substituting_a_parameter_with_an_effect_list_yields_an_effect_list_argument() {
        let world = world();
        let parameter = TypeParameterId(5);
        let argument = TypeArgument::Type(Type::Parameter(parameter));
        let replacement = TypeArgument::Effects(set(
            vec![instance(world.fail, world.api_error.clone())],
            Vec::new(),
        ));
        let substituted = substitute_argument(&argument, &[(parameter, replacement.clone())]);
        assert_eq!(substituted, replacement);
    }

    #[test]
    fn a_record_holding_a_function_contains_one() {
        let mut world = world();
        let holder = world.fixture.define_type(
            "Holder",
            project_module(),
            TypeKind::Record(vec![(
                "action".to_string(),
                function_type(Vec::new(), EffectSet::default(), Type::Unit),
            )]),
        );
        assert!(contains_function(
            &world.fixture.environment,
            &Type::Named {
                definition: holder,
                arguments: Vec::new(),
            }
        ));
    }

    #[test]
    fn a_narrower_effect_list_is_included_in_a_wider_one() {
        let mut world = world();
        let database = world.fixture.define_effect("Db", std_module(), Vec::new());
        let narrow = TypeArgument::Effects(set(vec![instance(database, Type::Unit)], Vec::new()));
        let wide = TypeArgument::Effects(set(
            vec![
                instance(database, Type::Unit),
                instance(world.http, Type::Unit),
            ],
            Vec::new(),
        ));
        assert!(arguments_include(
            std::slice::from_ref(&narrow),
            std::slice::from_ref(&wide)
        ));
        assert!(!arguments_include(
            std::slice::from_ref(&wide),
            std::slice::from_ref(&narrow)
        ));
    }

    #[test]
    fn a_wrong_type_argument_count_names_the_effect() {
        assert_eq!(
            type_argument_count_message(Some("Machine"), 2, 1),
            "`Machine` takes 2 type arguments, found 1"
        );
        assert_eq!(
            type_argument_count_message(Some("Spawn"), 1, 2),
            "`Spawn` takes 1 type argument, found 2"
        );
        assert_eq!(
            type_argument_count_message(Some("Log"), 0, 1),
            "`Log` takes no type arguments, found 1"
        );
    }

    #[test]
    fn a_record_of_data_contains_no_function() {
        let mut world = world();
        let counter =
            world
                .fixture
                .define_type("Counter", project_module(), TypeKind::Brand(Type::Int));
        assert!(!contains_function(
            &world.fixture.environment,
            &Type::Named {
                definition: counter,
                arguments: Vec::new(),
            }
        ));
    }
}
