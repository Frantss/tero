use crate::check::types::{
    EffectInstance, EffectSet, EffectVariable, InferenceVariable, Type, TypeArgument,
    TypeParameterId,
};

#[derive(Debug, Clone, Default)]
pub struct Inference {
    next_variable: u32,
    types: Vec<Option<Type>>,
    effects: Vec<Option<EffectSet>>,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub next_variable: u32,
    types: Vec<Option<Type>>,
    effects: Vec<Option<EffectSet>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mismatch {
    pub expected: Type,
    pub actual: Type,
    pub detail: Option<MismatchDetail>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MismatchDetail {
    AmbiguousInstance(EffectInstance),
}

impl Mismatch {
    fn new(expected: Type, actual: Type) -> Self {
        Self {
            expected,
            actual,
            detail: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Substitution {
    replacements: Vec<(TypeParameterId, TypeArgument)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ArgumentMismatch {
    Types(Mismatch),
    Effects,
}

impl Inference {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fresh_variable(&mut self) -> InferenceVariable {
        let variable = InferenceVariable(self.next_variable);
        self.next_variable += 1;
        self.types.push(None);
        self.effects.push(None);
        variable
    }

    pub fn fresh_type(&mut self) -> Type {
        Type::Variable(self.fresh_variable())
    }

    pub fn fresh_effect_variable(&mut self) -> EffectVariable {
        EffectVariable::Inference(self.fresh_variable())
    }

    pub fn fresh_effect_set(&mut self) -> EffectSet {
        EffectSet {
            instances: Vec::new(),
            variables: vec![self.fresh_effect_variable()],
        }
    }

    pub fn unify(&mut self, expected: &Type, actual: &Type) -> Result<(), Mismatch> {
        self.unify_types(expected, actual)
    }

    pub fn unify_arguments(
        &mut self,
        expected: &[TypeArgument],
        actual: &[TypeArgument],
    ) -> Result<(), Mismatch> {
        if expected.len() != actual.len() {
            return Err(Mismatch::new(Type::Unit, Type::Unit));
        }
        for (expected, actual) in expected.iter().zip(actual) {
            match (expected, actual) {
                (TypeArgument::Type(expected), TypeArgument::Type(actual)) => {
                    self.unify(expected, actual)?;
                }
                (TypeArgument::Effects(expected), TypeArgument::Effects(actual)) => {
                    self.unify_effects(expected, actual)
                        .map_err(|_| Mismatch::new(Type::Unit, Type::Unit))?;
                }
                _ => {
                    return Err(Mismatch::new(Type::Unit, Type::Unit));
                }
            }
        }
        Ok(())
    }

    pub fn bind_effects(&mut self, variable: InferenceVariable, set: EffectSet) {
        if set.variables.contains(&EffectVariable::Inference(variable)) {
            return;
        }
        if let Some(slot) = self.effects.get_mut(variable.0 as usize) {
            *slot = Some(set);
        }
    }

    pub fn effects_binding(&self, variable: InferenceVariable) -> Option<EffectSet> {
        self.effects
            .get(variable.0 as usize)
            .and_then(|binding| binding.clone())
    }

    pub fn resolve(&self, value: &Type) -> Type {
        match value {
            Type::Variable(variable) => match self.type_binding(*variable) {
                Some(bound) => self.resolve(&bound),
                None => value.clone(),
            },
            Type::NonZero(inner) => Type::NonZero(Box::new(self.resolve(inner))),
            Type::Array(inner) => Type::Array(Box::new(self.resolve(inner))),
            Type::Map(key, value) => {
                Type::Map(Box::new(self.resolve(key)), Box::new(self.resolve(value)))
            }
            Type::Set(inner) => Type::Set(Box::new(self.resolve(inner))),
            Type::Named {
                definition,
                arguments,
            } => Type::Named {
                definition: *definition,
                arguments: self.resolve_arguments(arguments),
            },
            Type::AnonymousRecord(fields) => Type::AnonymousRecord(
                fields
                    .iter()
                    .map(|(name, field)| (name.clone(), self.resolve(field)))
                    .collect(),
            ),
            Type::Function(function) => {
                Type::Function(Box::new(crate::check::types::FunctionType {
                    parameters: function
                        .parameters
                        .iter()
                        .map(|parameter| self.resolve(parameter))
                        .collect(),
                    effects: self.resolve_effects(&function.effects),
                    result: self.resolve(&function.result),
                }))
            }
            other => other.clone(),
        }
    }

    pub fn resolve_effects(&self, set: &EffectSet) -> EffectSet {
        let mut instances = Vec::new();
        let mut variables = Vec::new();
        self.collect_effects(set, &mut instances, &mut variables);
        EffectSet {
            instances,
            variables,
        }
    }

    pub fn resolve_instance(&self, instance: &EffectInstance) -> EffectInstance {
        EffectInstance {
            effect: instance.effect,
            arguments: self.resolve_arguments(&instance.arguments),
        }
    }

    pub fn resolve_arguments(&self, arguments: &[TypeArgument]) -> Vec<TypeArgument> {
        arguments
            .iter()
            .map(|argument| match argument {
                TypeArgument::Type(value) => TypeArgument::Type(self.resolve(value)),
                TypeArgument::Effects(set) => TypeArgument::Effects(self.resolve_effects(set)),
            })
            .collect()
    }

    pub fn resolve_substitution(&self, substitution: &Substitution) -> Substitution {
        Substitution {
            replacements: substitution
                .replacements
                .iter()
                .map(|(parameter, argument)| {
                    (
                        *parameter,
                        match argument {
                            TypeArgument::Type(value) => TypeArgument::Type(self.resolve(value)),
                            TypeArgument::Effects(set) => {
                                TypeArgument::Effects(self.resolve_effects(set))
                            }
                        },
                    )
                })
                .collect(),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            next_variable: self.next_variable,
            types: self.types.clone(),
            effects: self.effects.clone(),
        }
    }

    pub fn rollback(&mut self, snapshot: Snapshot) {
        self.next_variable = snapshot.next_variable;
        self.types = snapshot.types;
        self.effects = snapshot.effects;
    }

    pub fn instantiate(
        &mut self,
        parameters: &[TypeParameterId],
        effects: &[TypeParameterId],
    ) -> Substitution {
        let replacements: Vec<(TypeParameterId, TypeArgument)> = parameters
            .iter()
            .map(|parameter| {
                let argument = if effects.contains(parameter) {
                    TypeArgument::Effects(self.fresh_effect_set())
                } else {
                    TypeArgument::Type(self.fresh_type())
                };
                (*parameter, argument)
            })
            .collect();
        Substitution { replacements }
    }

    pub fn unresolved(&self, value: &Type) -> bool {
        !self.free_variables(value).is_empty()
    }

    pub fn free_variables(&self, value: &Type) -> Vec<InferenceVariable> {
        let mut variables = Vec::new();
        self.collect_variables(value, &mut variables);
        variables
    }

    fn collect_variables(&self, value: &Type, variables: &mut Vec<InferenceVariable>) {
        match value {
            Type::Variable(variable) => {
                if self.type_binding(*variable).is_none() && !variables.contains(variable) {
                    variables.push(*variable)
                }
            }
            Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
                self.collect_variables(inner, variables)
            }
            Type::Map(key, value) => {
                self.collect_variables(key, variables);
                self.collect_variables(value, variables);
            }
            Type::Named { arguments, .. } => {
                for argument in arguments {
                    self.collect_argument_variables(argument, variables)
                }
            }
            Type::AnonymousRecord(fields) => {
                for (_, field) in fields {
                    self.collect_variables(field, variables)
                }
            }
            Type::Function(function) => {
                for parameter in &function.parameters {
                    self.collect_variables(parameter, variables)
                }
                self.collect_variables(&function.result, variables);
                self.collect_effect_variables(&function.effects, variables);
            }
            _ => {}
        }
    }

    fn collect_argument_variables(
        &self,
        argument: &TypeArgument,
        variables: &mut Vec<InferenceVariable>,
    ) {
        match argument {
            TypeArgument::Type(value) => self.collect_variables(value, variables),
            TypeArgument::Effects(set) => self.collect_effect_variables(set, variables),
        }
    }

    fn collect_effect_variables(&self, set: &EffectSet, variables: &mut Vec<InferenceVariable>) {
        for instance in &set.instances {
            for argument in &instance.arguments {
                self.collect_argument_variables(argument, variables)
            }
        }
        for variable in &set.variables {
            let EffectVariable::Inference(variable) = variable else {
                continue;
            };
            match self.effects_binding(*variable) {
                Some(bound) => self.collect_effect_variables(&bound, variables),
                None => {
                    if !variables.contains(variable) {
                        variables.push(*variable)
                    }
                }
            }
        }
    }

    fn collect_effects(
        &self,
        set: &EffectSet,
        instances: &mut Vec<EffectInstance>,
        variables: &mut Vec<EffectVariable>,
    ) {
        for instance in &set.instances {
            let resolved = self.resolve_instance(instance);
            if !instances.contains(&resolved) {
                instances.push(resolved)
            }
        }
        for variable in &set.variables {
            match variable {
                EffectVariable::Parameter(_) => {
                    if !variables.contains(variable) {
                        variables.push(*variable)
                    }
                }
                EffectVariable::Inference(inference) => match self.effects_binding(*inference) {
                    Some(bound) => {
                        let mut bound_instances = Vec::new();
                        let mut bound_variables = Vec::new();
                        self.collect_effects(&bound, &mut bound_instances, &mut bound_variables);
                        for instance in bound_instances {
                            if !instances.contains(&instance) {
                                instances.push(instance)
                            }
                        }
                        for variable in bound_variables {
                            if !variables.contains(&variable) {
                                variables.push(variable)
                            }
                        }
                    }
                    None => {
                        if !variables.contains(variable) {
                            variables.push(*variable)
                        }
                    }
                },
            }
        }
    }

    fn type_binding(&self, variable: InferenceVariable) -> Option<Type> {
        self.types
            .get(variable.0 as usize)
            .and_then(|binding| binding.clone())
    }

    fn unify_types(&mut self, expected: &Type, actual: &Type) -> Result<(), Mismatch> {
        let expected_resolved = self.resolve(expected);
        let actual_resolved = self.resolve(actual);
        match (&expected_resolved, &actual_resolved) {
            (Type::Variable(variable), other) | (other, Type::Variable(variable)) => {
                self.bind_type(*variable, other.clone())
            }
            (Type::Never, _) | (_, Type::Never) => Ok(()),
            (Type::NonZero(expected), Type::NonZero(actual))
            | (Type::Array(expected), Type::Array(actual))
            | (Type::Set(expected), Type::Set(actual)) => self.unify_types(expected, actual),
            (Type::Map(expected_key, expected_value), Type::Map(actual_key, actual_value)) => {
                self.unify_types(expected_key, actual_key)?;
                self.unify_types(expected_value, actual_value)
            }
            (
                Type::Named {
                    definition: expected_definition,
                    arguments: expected_arguments,
                },
                Type::Named {
                    definition: actual_definition,
                    arguments: actual_arguments,
                },
            ) if expected_definition == actual_definition => self
                .unify_arguments(expected_arguments, actual_arguments)
                .map_err(|_| Mismatch::new(expected_resolved.clone(), actual_resolved.clone())),
            (Type::AnonymousRecord(expected_fields), Type::AnonymousRecord(actual_fields)) => {
                if expected_fields.len() != actual_fields.len() {
                    return Err(Mismatch::new(
                        expected_resolved.clone(),
                        actual_resolved.clone(),
                    ));
                }
                for (name, expected_field) in expected_fields {
                    let Some((_, actual_field)) = actual_fields
                        .iter()
                        .find(|(actual_name, _)| actual_name == name)
                    else {
                        return Err(Mismatch::new(
                            expected_resolved.clone(),
                            actual_resolved.clone(),
                        ));
                    };
                    self.unify_types(expected_field, actual_field)?;
                }
                Ok(())
            }
            (Type::Function(expected), Type::Function(actual)) => {
                if expected.parameters.len() != actual.parameters.len() {
                    return Err(Mismatch::new(
                        expected_resolved.clone(),
                        actual_resolved.clone(),
                    ));
                }
                for (expected_parameter, actual_parameter) in
                    expected.parameters.iter().zip(&actual.parameters)
                {
                    self.unify_types(expected_parameter, actual_parameter)?;
                }
                self.unify_types(&expected.result, &actual.result)?;
                let function_mismatch = || {
                    Mismatch::new(
                        Type::Function(expected.clone()),
                        Type::Function(actual.clone()),
                    )
                };
                if actual.effects.is_empty() {
                    for variable in &expected.effects.variables {
                        if let EffectVariable::Inference(variable) = variable {
                            self.bind_effects(*variable, EffectSet::default());
                        }
                    }
                    self.default_absent_instance_arguments(&expected.effects);
                    return Ok(());
                }
                if expected.effects.is_empty() && actual.effects.is_empty() {
                    return Ok(());
                }
                match crate::check::effects::rows::fit_effects(
                    self,
                    &expected.effects,
                    &actual.effects,
                ) {
                    Ok(()) => Ok(()),
                    Err(crate::check::effects::rows::EffectFitError::Ambiguous(instance)) => {
                        Err(Mismatch {
                            expected: Type::Function(expected.clone()),
                            actual: Type::Function(actual.clone()),
                            detail: Some(MismatchDetail::AmbiguousInstance(instance)),
                        })
                    }
                    Err(crate::check::effects::rows::EffectFitError::Mismatch) => {
                        Err(function_mismatch())
                    }
                }
            }
            (expected, actual) if expected == actual => Ok(()),
            _ => Err(Mismatch::new(
                expected_resolved.clone(),
                actual_resolved.clone(),
            )),
        }
    }

    fn default_absent_instance_arguments(&mut self, set: &EffectSet) {
        let set = self.resolve_effects(set);
        for instance in &set.instances {
            for argument in &instance.arguments {
                self.default_absent_argument(argument);
            }
        }
    }

    fn default_absent_argument(&mut self, argument: &TypeArgument) {
        match argument {
            TypeArgument::Type(value) => self.default_absent_type(value),
            TypeArgument::Effects(set) => self.default_absent_instance_arguments(set),
        }
    }

    fn default_absent_type(&mut self, value: &Type) {
        match self.resolve(value) {
            Type::Variable(variable) => {
                let _ = self.unify(&Type::Variable(variable), &Type::Never);
            }
            Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
                self.default_absent_type(&inner)
            }
            Type::Map(key, value) => {
                self.default_absent_type(&key);
                self.default_absent_type(&value);
            }
            Type::Named { arguments, .. } => {
                for argument in &arguments {
                    self.default_absent_argument(argument);
                }
            }
            Type::AnonymousRecord(fields) => {
                for (_, field) in &fields {
                    self.default_absent_type(field);
                }
            }
            Type::Function(function) => {
                for parameter in &function.parameters {
                    self.default_absent_type(parameter);
                }
                self.default_absent_type(&function.result);
            }
            _ => {}
        }
    }

    fn bind_type(&mut self, variable: InferenceVariable, value: Type) -> Result<(), Mismatch> {
        if let Type::Variable(other) = &value
            && *other == variable
        {
            return Ok(());
        }
        if self.occurs(variable, &value) {
            return Err(Mismatch::new(Type::Variable(variable), value));
        }
        if let Some(slot) = self.types.get_mut(variable.0 as usize) {
            *slot = Some(value);
        }
        Ok(())
    }

    fn occurs(&self, variable: InferenceVariable, value: &Type) -> bool {
        match value {
            Type::Variable(other) => *other == variable,
            Type::NonZero(inner) | Type::Array(inner) | Type::Set(inner) => {
                self.occurs(variable, inner)
            }
            Type::Map(key, value) => self.occurs(variable, key) || self.occurs(variable, value),
            Type::Named { arguments, .. } => arguments.iter().any(|argument| match argument {
                TypeArgument::Type(value) => self.occurs(variable, value),
                TypeArgument::Effects(set) => self.effect_occurs(variable, set),
            }),
            Type::AnonymousRecord(fields) => {
                fields.iter().any(|(_, field)| self.occurs(variable, field))
            }
            Type::Function(function) => {
                function
                    .parameters
                    .iter()
                    .any(|parameter| self.occurs(variable, parameter))
                    || self.occurs(variable, &function.result)
                    || self.effect_occurs(variable, &function.effects)
            }
            _ => false,
        }
    }

    fn effect_occurs(&self, variable: InferenceVariable, set: &EffectSet) -> bool {
        set.instances.iter().any(|instance| {
            instance.arguments.iter().any(|argument| match argument {
                TypeArgument::Type(value) => self.occurs(variable, value),
                TypeArgument::Effects(set) => self.effect_occurs(variable, set),
            })
        }) || set
            .variables
            .iter()
            .any(|entry| matches!(entry, EffectVariable::Inference(other) if *other == variable))
    }

    fn unify_effects(
        &mut self,
        expected: &EffectSet,
        actual: &EffectSet,
    ) -> Result<(), ArgumentMismatch> {
        let expected = self.resolve_effects(expected);
        let actual = self.resolve_effects(actual);
        if same_effect_set(&expected, &actual) {
            return Ok(());
        }
        match (expected.variables.as_slice(), actual.variables.as_slice()) {
            ([EffectVariable::Inference(variable)], _) => {
                let mut rest = actual.clone();
                rest.variables
                    .retain(|entry| entry != &EffectVariable::Inference(*variable));
                self.bind_effects(*variable, rest);
                Ok(())
            }
            (_, [EffectVariable::Inference(variable)]) => {
                let mut rest = expected.clone();
                rest.variables
                    .retain(|entry| entry != &EffectVariable::Inference(*variable));
                self.bind_effects(*variable, rest);
                Ok(())
            }
            _ => Err(ArgumentMismatch::Effects),
        }
    }
}

fn same_effect_set(left: &EffectSet, right: &EffectSet) -> bool {
    left.variables.len() == right.variables.len()
        && left
            .variables
            .iter()
            .all(|variable| right.variables.contains(variable))
        && left.instances.len() == right.instances.len()
        && left
            .instances
            .iter()
            .all(|instance| right.instances.contains(instance))
}

impl Substitution {
    pub fn from_pairs(replacements: Vec<(TypeParameterId, TypeArgument)>) -> Self {
        Self { replacements }
    }

    pub fn arguments(&self) -> Vec<TypeArgument> {
        self.replacements
            .iter()
            .map(|(_, argument)| argument.clone())
            .collect()
    }

    pub fn type_for(&self, parameter: TypeParameterId) -> Option<&Type> {
        self.replacements.iter().find_map(|(candidate, argument)| {
            if *candidate == parameter {
                match argument {
                    TypeArgument::Type(value) => Some(value),
                    TypeArgument::Effects(_) => None,
                }
            } else {
                None
            }
        })
    }

    pub fn effects_for(&self, parameter: TypeParameterId) -> Option<&EffectSet> {
        self.replacements.iter().find_map(|(candidate, argument)| {
            if *candidate == parameter {
                match argument {
                    TypeArgument::Effects(value) => Some(value),
                    TypeArgument::Type(_) => None,
                }
            } else {
                None
            }
        })
    }

    pub fn apply(&self, value: &Type) -> Type {
        match value {
            Type::Parameter(parameter) => match self.type_for(*parameter) {
                Some(replacement) => replacement.clone(),
                None => value.clone(),
            },
            Type::NonZero(inner) => Type::NonZero(Box::new(self.apply(inner))),
            Type::Array(inner) => Type::Array(Box::new(self.apply(inner))),
            Type::Map(key, value) => {
                Type::Map(Box::new(self.apply(key)), Box::new(self.apply(value)))
            }
            Type::Set(inner) => Type::Set(Box::new(self.apply(inner))),
            Type::Named {
                definition,
                arguments,
            } => Type::Named {
                definition: *definition,
                arguments: arguments
                    .iter()
                    .map(|argument| match argument {
                        TypeArgument::Type(value) => TypeArgument::Type(self.apply(value)),
                        TypeArgument::Effects(set) => {
                            TypeArgument::Effects(self.apply_effects(set))
                        }
                    })
                    .collect(),
            },
            Type::AnonymousRecord(fields) => Type::AnonymousRecord(
                fields
                    .iter()
                    .map(|(name, field)| (name.clone(), self.apply(field)))
                    .collect(),
            ),
            Type::Function(function) => {
                Type::Function(Box::new(crate::check::types::FunctionType {
                    parameters: function
                        .parameters
                        .iter()
                        .map(|parameter| self.apply(parameter))
                        .collect(),
                    effects: self.apply_effects(&function.effects),
                    result: self.apply(&function.result),
                }))
            }
            other => other.clone(),
        }
    }

    pub fn apply_effects(&self, set: &EffectSet) -> EffectSet {
        let mut instances: Vec<EffectInstance> = set
            .instances
            .iter()
            .map(|instance| self.apply_instance(instance))
            .collect();
        let mut variables: Vec<EffectVariable> = set
            .variables
            .iter()
            .flat_map(|variable| match variable {
                EffectVariable::Parameter(parameter) => {
                    let mut expanded = Vec::new();
                    if let Some(replacement) = self.effects_for(*parameter) {
                        for instance in &replacement.instances {
                            if !instances.contains(instance) {
                                instances.push(instance.clone())
                            }
                        }
                        expanded.extend(replacement.variables.iter().cloned());
                    } else {
                        expanded.push(*variable);
                    }
                    expanded
                }
                other => vec![*other],
            })
            .collect();
        variables.dedup();
        EffectSet {
            instances,
            variables,
        }
    }

    pub fn apply_instance(&self, instance: &EffectInstance) -> EffectInstance {
        EffectInstance {
            effect: instance.effect,
            arguments: instance
                .arguments
                .iter()
                .map(|argument| match argument {
                    TypeArgument::Type(value) => TypeArgument::Type(self.apply(value)),
                    TypeArgument::Effects(set) => TypeArgument::Effects(self.apply_effects(set)),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::types::{EffectInstance, EffectSet, EffectVariable, Type, TypeArgument};
    use crate::resolve::DefinitionId;

    #[test]
    fn anonymous_records_unify_in_any_field_order() {
        let mut inference = Inference::new();
        let left = Type::AnonymousRecord(vec![
            ("a".to_string(), Type::Int),
            ("b".to_string(), Type::String),
        ]);
        let right = Type::AnonymousRecord(vec![
            ("b".to_string(), Type::String),
            ("a".to_string(), Type::Int),
        ]);
        assert!(inference.unify(&left, &right).is_ok());
    }

    #[test]
    fn never_fits_any_type() {
        let mut inference = Inference::new();
        assert!(inference.unify(&Type::Int, &Type::Never).is_ok());
        assert!(inference.unify(&Type::Never, &Type::String).is_ok());
    }

    #[test]
    fn rejects_recursive_types() {
        let mut inference = Inference::new();
        let variable = inference.fresh_type();
        let array = Type::Array(Box::new(variable.clone()));
        assert!(inference.unify(&variable, &array).is_err());
    }

    #[test]
    fn rollback_restores_bindings_and_variables() {
        let mut inference = Inference::new();
        let first = inference.fresh_variable();
        let snapshot = inference.snapshot();
        let second = inference.fresh_variable();
        assert!(inference.unify(&Type::Variable(first), &Type::Int).is_ok());
        inference.rollback(snapshot);
        assert_eq!(
            inference.resolve(&Type::Variable(first)),
            Type::Variable(first)
        );
        assert_eq!(
            inference.resolve(&Type::Variable(second)),
            Type::Variable(second)
        );
    }

    #[test]
    fn effect_variables_flatten_into_their_binding() {
        let mut inference = Inference::new();
        let variable = inference.fresh_variable();
        let instance = EffectInstance {
            effect: DefinitionId(3),
            arguments: Vec::new(),
        };
        inference.bind_effects(
            variable,
            EffectSet {
                instances: vec![instance.clone()],
                variables: Vec::new(),
            },
        );
        let set = EffectSet {
            instances: Vec::new(),
            variables: vec![EffectVariable::Inference(variable)],
        };
        let resolved = inference.resolve_effects(&set);
        assert_eq!(resolved.instances, vec![instance]);
        assert!(resolved.variables.is_empty());
    }

    #[test]
    fn resolving_named_arguments_visits_effect_sets() {
        let mut inference = Inference::new();
        let inner = inference.fresh_type();
        let value = Type::Named {
            definition: DefinitionId(1),
            arguments: vec![TypeArgument::Type(Type::Array(Box::new(inner.clone())))],
        };
        assert!(inference.unify(&inner, &Type::Int).is_ok());
        assert_eq!(
            inference.resolve(&value),
            Type::Named {
                definition: DefinitionId(1),
                arguments: vec![TypeArgument::Type(Type::Array(Box::new(Type::Int)))],
            }
        );
    }
}
