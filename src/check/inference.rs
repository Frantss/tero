use std::collections::{HashMap, HashSet};

use super::types::Type;

#[derive(Default)]
pub struct Substitution {
    bindings: Vec<Option<Type>>,
}

impl Substitution {
    pub fn fresh(&mut self) -> Type {
        let identifier = self.bindings.len() as u32;
        self.bindings.push(None);
        Type::Variable(identifier)
    }

    pub fn resolve(&self, value_type: &Type) -> Type {
        match value_type {
            Type::Variable(identifier) => match &self.bindings[*identifier as usize] {
                Some(bound) => self.resolve(bound),
                None => value_type.clone(),
            },
            Type::Result(value, error) => {
                Type::Result(Box::new(self.resolve(value)), Box::new(self.resolve(error)))
            }
            other => other.clone(),
        }
    }

    pub fn unify(&mut self, left: &Type, right: &Type) -> bool {
        match (self.resolve(left), self.resolve(right)) {
            (Type::Variable(first), Type::Variable(second)) if first == second => true,
            (Type::Variable(identifier), other) | (other, Type::Variable(identifier)) => {
                if free_variables(&other).contains(&identifier) {
                    return false;
                }
                self.bindings[identifier as usize] = Some(other);
                true
            }
            (Type::Result(left_value, left_error), Type::Result(right_value, right_error)) => {
                self.unify(&left_value, &right_value) && self.unify(&left_error, &right_error)
            }
            (left, right) => left == right,
        }
    }

    pub fn unify_or_restore(&mut self, left: &Type, right: &Type) -> bool {
        let saved = self.bindings.clone();
        let unified = self.unify(left, right);
        if !unified {
            self.bindings = saved;
        }
        unified
    }

    pub fn instantiate(&mut self, value_type: &Type) -> Type {
        let resolved = self.resolve(value_type);
        self.instantiate_resolved(&resolved, &mut HashMap::new())
    }

    fn instantiate_resolved(
        &mut self,
        value_type: &Type,
        replacements: &mut HashMap<u32, Type>,
    ) -> Type {
        match value_type {
            Type::Variable(identifier) => {
                if let Some(replacement) = replacements.get(identifier) {
                    return replacement.clone();
                }
                let replacement = self.fresh();
                replacements.insert(*identifier, replacement.clone());
                replacement
            }
            Type::Result(value, error) => Type::Result(
                Box::new(self.instantiate_resolved(value, replacements)),
                Box::new(self.instantiate_resolved(error, replacements)),
            ),
            other => other.clone(),
        }
    }
}

pub fn free_variables(value_type: &Type) -> Vec<u32> {
    match value_type {
        Type::Variable(identifier) => vec![*identifier],
        Type::Result(value, error) => {
            let mut variables = free_variables(value);
            variables.extend(free_variables(error));
            variables
        }
        _ => Vec::new(),
    }
}

pub fn replace_variables_with_never(value_type: &Type, replaced: &HashSet<u32>) -> Type {
    match value_type {
        Type::Variable(identifier) if replaced.contains(identifier) => Type::Never,
        Type::Result(value, error) => Type::Result(
            Box::new(replace_variables_with_never(value, replaced)),
            Box::new(replace_variables_with_never(error, replaced)),
        ),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result_of(value: Type, error: Type) -> Type {
        Type::Result(Box::new(value), Box::new(error))
    }

    #[test]
    fn unifies_variables_inside_results() {
        let mut substitution = Substitution::default();
        let value = substitution.fresh();
        let error = substitution.fresh();
        let open = result_of(value, Type::Text);
        let other_open = result_of(Type::Int, error);
        assert!(substitution.unify(&open, &other_open));
        assert_eq!(
            substitution.resolve(&open),
            result_of(Type::Int, Type::Text)
        );
    }

    #[test]
    fn rejects_mismatching_types() {
        let mut substitution = Substitution::default();
        assert!(!substitution.unify(&Type::Int, &Type::Text));
    }

    #[test]
    fn rejects_infinite_types() {
        let mut substitution = Substitution::default();
        let variable = substitution.fresh();
        let nested = result_of(variable.clone(), Type::Int);
        assert!(!substitution.unify(&variable, &nested));
    }

    #[test]
    fn failed_unification_leaves_no_partial_bindings() {
        let mut substitution = Substitution::default();
        let value = substitution.fresh();
        let open = result_of(value.clone(), Type::Int);
        assert!(!substitution.unify_or_restore(&open, &result_of(Type::Text, Type::Bool)));
        assert_eq!(substitution.resolve(&value), value);
        assert!(substitution.unify_or_restore(&open, &result_of(Type::Text, Type::Int)));
        assert_eq!(substitution.resolve(&value), Type::Text);
    }

    #[test]
    fn instantiate_gives_each_variable_a_fresh_copy() {
        let mut substitution = Substitution::default();
        let variable = substitution.fresh();
        let open = result_of(variable.clone(), Type::Text);
        let first = substitution.instantiate(&open);
        assert!(substitution.unify(&first, &result_of(Type::Int, Type::Text)));
        assert_eq!(substitution.resolve(&variable), variable);
    }
}
