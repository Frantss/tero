use crate::check::infer::Inference;
use crate::check::types::{EffectInstance, EffectSet, EffectVariable, TypeArgument};

#[derive(Debug, Clone, PartialEq)]
pub enum EffectFitError {
    Mismatch,
    Ambiguous(EffectInstance),
}

pub fn fit_effects(
    inference: &mut Inference,
    expected: &EffectSet,
    actual: &EffectSet,
) -> Result<(), EffectFitError> {
    let expected = inference.resolve_effects(expected);
    let actual = inference.resolve_effects(actual);
    if expected.variables.len() > 1 {
        return Err(EffectFitError::Mismatch);
    }
    let mut remaining_instances = actual.instances.clone();
    let mut remaining_variables = actual.variables.clone();
    for expected_instance in &expected.instances {
        let index = match choose_instance(inference, expected_instance, &remaining_instances) {
            Ok(Some(index)) => index,
            Ok(None) => continue,
            Err(ambiguous) => {
                if let Some(EffectVariable::Inference(variable)) = expected.variables.first() {
                    inference.bind_effects(
                        *variable,
                        EffectSet {
                            instances: remaining_instances.clone(),
                            variables: remaining_variables.clone(),
                        },
                    );
                }
                return Err(ambiguous);
            }
        };
        let instance = remaining_instances.remove(index);
        if inference
            .unify_arguments(&expected_instance.arguments, &instance.arguments)
            .is_err()
        {
            return Err(EffectFitError::Mismatch);
        }
    }
    match expected.variables.first() {
        Some(EffectVariable::Inference(variable)) => {
            inference.bind_effects(
                *variable,
                EffectSet {
                    instances: remaining_instances,
                    variables: remaining_variables,
                },
            );
        }
        Some(EffectVariable::Parameter(parameter)) => {
            if let Some(index) = remaining_variables
                .iter()
                .position(|candidate| *candidate == EffectVariable::Parameter(*parameter))
            {
                remaining_variables.remove(index);
            }
            if !remaining_instances.is_empty() || !remaining_variables.is_empty() {
                return Err(EffectFitError::Mismatch);
            }
        }
        None => {
            if !remaining_instances.is_empty() || !remaining_variables.is_empty() {
                return Err(EffectFitError::Mismatch);
            }
        }
    }
    Ok(())
}

fn choose_instance(
    inference: &mut Inference,
    expected: &EffectInstance,
    remaining: &[EffectInstance],
) -> Result<Option<usize>, EffectFitError> {
    let candidates: Vec<usize> = remaining
        .iter()
        .enumerate()
        .filter(|(_, instance)| instance.effect == expected.effect)
        .map(|(index, _)| index)
        .collect();
    match candidates.as_slice() {
        [] => Ok(None),
        [index] => Ok(Some(*index)),
        _ => {
            if !arguments_determined(inference, &expected.arguments) {
                return Err(EffectFitError::Ambiguous(expected.clone()));
            }
            let snapshot = inference.snapshot();
            let mut fitting = Vec::new();
            for index in &candidates {
                inference.rollback(snapshot.clone());
                if inference
                    .unify_arguments(&expected.arguments, &remaining[*index].arguments)
                    .is_ok()
                {
                    fitting.push(*index);
                }
            }
            inference.rollback(snapshot);
            Ok(fitting.first().copied())
        }
    }
}

fn arguments_determined(inference: &Inference, arguments: &[TypeArgument]) -> bool {
    arguments
        .iter()
        .all(|argument| argument_determined(inference, argument))
}

fn argument_determined(inference: &Inference, argument: &TypeArgument) -> bool {
    match argument {
        TypeArgument::Type(value) => inference.free_variables(value).is_empty(),
        TypeArgument::Effects(set) => {
            let set = inference.resolve_effects(set);
            set.variables.is_empty()
                && set
                    .instances
                    .iter()
                    .all(|instance| arguments_determined(inference, &instance.arguments))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::types::{Type, TypeArgument};
    use crate::resolve::DefinitionId;

    fn fail(argument: Type) -> EffectInstance {
        EffectInstance {
            effect: DefinitionId(3),
            arguments: vec![TypeArgument::Type(argument)],
        }
    }

    fn set(instances: Vec<EffectInstance>) -> EffectSet {
        EffectSet {
            instances,
            variables: Vec::new(),
        }
    }

    #[test]
    fn two_instances_of_one_effect_with_equal_types_fit() {
        let mut inference = Inference::new();
        let expected = set(vec![fail(Type::Int), fail(Type::String)]);
        let actual = set(vec![fail(Type::String), fail(Type::Int)]);
        assert!(fit_effects(&mut inference, &expected, &actual).is_ok());
    }

    #[test]
    fn a_known_instance_picks_its_matching_actual_and_leaves_the_rest_to_the_variable() {
        let mut inference = Inference::new();
        let rest = inference.fresh_effect_variable();
        let expected = EffectSet {
            instances: vec![fail(Type::Int)],
            variables: vec![rest],
        };
        let actual = set(vec![fail(Type::Int), fail(Type::String)]);
        assert!(fit_effects(&mut inference, &expected, &actual).is_ok());
        let bound = inference.resolve_effects(&EffectSet {
            instances: Vec::new(),
            variables: vec![rest],
        });
        assert_eq!(bound.instances, vec![fail(Type::String)]);
    }

    #[test]
    fn an_undetermined_instance_reports_the_ambiguity() {
        let mut inference = Inference::new();
        let error = inference.fresh_type();
        let rest = inference.fresh_effect_variable();
        let expected = EffectSet {
            instances: vec![fail(error)],
            variables: vec![rest],
        };
        let actual = set(vec![fail(Type::Int), fail(Type::String)]);
        assert!(matches!(
            fit_effects(&mut inference, &expected, &actual),
            Err(EffectFitError::Ambiguous(_))
        ));
    }
}
