use crate::check::infer::{Inference, Mismatch};
use crate::check::types::{EffectSet, EffectVariable, FunctionType, Type};

pub fn fit_effects(
    inference: &mut Inference,
    expected: &EffectSet,
    actual: &EffectSet,
) -> Result<(), Mismatch> {
    let expected = inference.resolve_effects(expected);
    let actual = inference.resolve_effects(actual);
    if expected.variables.len() > 1 {
        return Err(mismatch(&expected, &actual));
    }
    let mut remaining_instances = actual.instances.clone();
    let mut remaining_variables = actual.variables.clone();
    for expected_instance in &expected.instances {
        let mut matching = remaining_instances
            .iter()
            .enumerate()
            .filter(|(_, instance)| instance.effect == expected_instance.effect);
        let Some((index, instance)) = matching.next() else {
            return Err(mismatch(&expected, &actual));
        };
        if matching.next().is_some() {
            return Err(mismatch(&expected, &actual));
        }
        let instance = instance.clone();
        remaining_instances.remove(index);
        if inference
            .unify_arguments(&expected_instance.arguments, &instance.arguments)
            .is_err()
        {
            return Err(mismatch(&expected, &actual));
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
                return Err(mismatch(&expected, &actual));
            }
        }
        None => {
            if !remaining_instances.is_empty() || !remaining_variables.is_empty() {
                return Err(mismatch(&expected, &actual));
            }
        }
    }
    Ok(())
}

fn mismatch(expected: &EffectSet, actual: &EffectSet) -> Mismatch {
    Mismatch {
        expected: effects_type(expected),
        actual: effects_type(actual),
    }
}

fn effects_type(effects: &EffectSet) -> Type {
    Type::Function(Box::new(FunctionType {
        parameters: Vec::new(),
        effects: effects.clone(),
        result: Type::Unit,
    }))
}
