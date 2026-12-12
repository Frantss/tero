use std::collections::HashSet;

use crate::check::program::Environment;
use crate::check::types::{EffectInstance, EffectSet, Type, TypeArgument, TypeParameterId};
use crate::resolve::{DefinitionId, ResolvedProgram};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Used {
    Function(DefinitionId),
    Handler(DefinitionId),
    Machine(DefinitionId),
    Operation {
        effect: DefinitionId,
        operation: u32,
    },
}

#[derive(Debug, Clone)]
pub struct KeyUse {
    pub used: Used,
    pub arguments: Vec<TypeArgument>,
}

impl KeyUse {
    pub fn definition(definition: DefinitionId, arguments: Vec<TypeArgument>) -> Self {
        Self {
            used: Used::Function(definition),
            arguments,
        }
    }
}

#[derive(Debug, Default)]
pub struct KeyFacts {
    pub direct: HashSet<TypeParameterId>,
    pub uses: Vec<KeyUse>,
}

impl KeyFacts {
    pub fn merge(&mut self, other: KeyFacts) {
        self.direct.extend(other.direct);
        self.uses.extend(other.uses);
    }

    pub fn mark_effect_arguments(&mut self, set: &EffectSet) {
        for instance in &set.instances {
            for argument in &instance.arguments {
                collect_parameters(argument, &mut self.direct);
            }
        }
    }

    pub fn mark_instance(&mut self, instance: &EffectInstance) {
        for argument in &instance.arguments {
            collect_parameters(argument, &mut self.direct);
        }
    }

    pub fn mark_signature_type(&mut self, value: &Type) {
        match value {
            Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
                self.mark_signature_type(inner)
            }
            Type::Map(key, value) => {
                self.mark_signature_type(key);
                self.mark_signature_type(value);
            }
            Type::Named { arguments, .. } => {
                for argument in arguments {
                    self.mark_signature_argument(argument);
                }
            }
            Type::AnonymousRecord(fields) => {
                for (_, field) in fields {
                    self.mark_signature_type(field);
                }
            }
            Type::Function(function) => {
                for parameter in &function.parameters {
                    self.mark_signature_type(parameter);
                }
                self.mark_signature_type(&function.result);
                self.mark_effect_arguments(&function.effects);
            }
            _ => {}
        }
    }

    fn mark_signature_argument(&mut self, argument: &TypeArgument) {
        match argument {
            TypeArgument::Type(value) => self.mark_signature_type(value),
            TypeArgument::Effects(set) => self.mark_effect_arguments(set),
        }
    }
}

fn collect_parameters(argument: &TypeArgument, out: &mut HashSet<TypeParameterId>) {
    match argument {
        TypeArgument::Type(value) => collect_type_parameters(value, out),
        TypeArgument::Effects(set) => {
            for instance in &set.instances {
                for argument in &instance.arguments {
                    collect_parameters(argument, out);
                }
            }
            for variable in &set.variables {
                if let crate::check::types::EffectVariable::Parameter(parameter) = variable {
                    out.insert(*parameter);
                }
            }
        }
    }
}

fn collect_type_parameters(value: &Type, out: &mut HashSet<TypeParameterId>) {
    match value {
        Type::Parameter(parameter) => {
            out.insert(*parameter);
        }
        Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
            collect_type_parameters(inner, out)
        }
        Type::Map(key, value) => {
            collect_type_parameters(key, out);
            collect_type_parameters(value, out);
        }
        Type::Named { arguments, .. } => {
            for argument in arguments {
                collect_parameters(argument, out);
            }
        }
        Type::AnonymousRecord(fields) => {
            for (_, field) in fields {
                collect_type_parameters(field, out);
            }
        }
        Type::Function(function) => {
            for parameter in &function.parameters {
                collect_type_parameters(parameter, out);
            }
            collect_type_parameters(&function.result, out);
            for instance in &function.effects.instances {
                for argument in &instance.arguments {
                    collect_parameters(argument, out);
                }
            }
            for variable in &function.effects.variables {
                if let crate::check::types::EffectVariable::Parameter(parameter) = variable {
                    out.insert(*parameter);
                }
            }
        }
        _ => {}
    }
}

pub fn mark_signature(
    facts: &mut KeyFacts,
    program: &ResolvedProgram,
    environment: &Environment,
    definition: DefinitionId,
) {
    match environment.functions.get(&definition) {
        Some(signature) => {
            for parameter in &signature.parameters {
                facts.mark_signature_type(parameter);
            }
            facts.mark_signature_type(&signature.result);
            facts.mark_effect_arguments(&signature.effects);
        }
        None => {
            if let Some(signature) = environment.handlers.get(&definition) {
                for parameter in &signature.parameters {
                    facts.mark_signature_type(parameter);
                }
                facts.mark_effect_arguments(&signature.effects);
                facts.mark_instance(&signature.provides);
            } else if let Some(signature) = environment.machines.get(&definition) {
                for parameter in &signature.parameters {
                    facts.mark_signature_type(parameter);
                }
                facts.mark_effect_arguments(&signature.effects);
                facts.mark_instance(&signature.provides);
            } else if let Some(effect) = environment.effects.get(&definition) {
                for operation in &effect.operations {
                    for parameter in &operation.parameters {
                        facts.mark_signature_type(parameter);
                    }
                    facts.mark_signature_type(&operation.result);
                    facts.mark_effect_arguments(&operation.effects);
                }
            }
        }
    }
    let _ = program;
}

pub fn compute_key_relevant(
    facts: KeyFacts,
    environment: &Environment,
) -> HashSet<TypeParameterId> {
    let mut relevant = facts.direct;
    loop {
        let mut changed = false;
        for usage in &facts.uses {
            let Some(parameters) = used_parameters(environment, usage.used) else {
                continue;
            };
            for (index, parameter) in parameters.iter().enumerate() {
                if !relevant.contains(parameter) {
                    continue;
                }
                let Some(argument) = usage.arguments.get(index) else {
                    continue;
                };
                let mut found = HashSet::new();
                collect_parameters(argument, &mut found);
                for parameter in found {
                    if relevant.insert(parameter) {
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    relevant
}

fn used_parameters(environment: &Environment, used: Used) -> Option<Vec<TypeParameterId>> {
    match used {
        Used::Function(definition) => environment
            .functions
            .get(&definition)
            .map(|signature| signature.type_parameters.clone()),
        Used::Handler(definition) => environment
            .handlers
            .get(&definition)
            .map(|signature| signature.type_parameters.clone()),
        Used::Machine(definition) => environment
            .machines
            .get(&definition)
            .map(|signature| signature.type_parameters.clone()),
        Used::Operation { effect, operation } => environment
            .effects
            .get(&effect)
            .and_then(|info| info.operations.get(operation as usize))
            .map(|signature| signature.type_parameters.clone()),
    }
}
