use std::fmt;

use crate::syntax::ast::{Pattern, PatternKind};

use super::declarations::{Declarations, TypeKind};
use super::types::Type;

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Wildcard,
    Constructor {
        name: String,
        field_names: Vec<String>,
        arguments: Vec<Shape>,
    },
}

struct Signature {
    name: String,
    field_names: Vec<String>,
    field_types: Vec<Type>,
}

impl Signature {
    fn nullary(name: &str) -> Self {
        Self {
            name: name.to_string(),
            field_names: Vec::new(),
            field_types: Vec::new(),
        }
    }

    fn positional(name: &str, field_type: &Type) -> Self {
        Self {
            name: name.to_string(),
            field_names: Vec::new(),
            field_types: vec![field_type.clone()],
        }
    }

    fn shape(&self, arguments: Vec<Shape>) -> Shape {
        Shape::Constructor {
            name: self.name.clone(),
            field_names: self.field_names.clone(),
            arguments,
        }
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        let Shape::Constructor {
            name,
            field_names,
            arguments,
        } = self
        else {
            return write!(formatter, "_");
        };
        if arguments.is_empty() {
            return write!(formatter, "{name}");
        }
        if field_names.is_empty() {
            return write!(formatter, "{name}({})", arguments[0]);
        }
        let mut parts: Vec<String> = field_names
            .iter()
            .zip(arguments)
            .filter(|(_, argument)| **argument != Shape::Wildcard)
            .map(|(field, argument)| format!("{field}: {argument}"))
            .collect();
        parts.push("..".to_string());
        write!(formatter, "{name} {{ {} }}", parts.join(", "))
    }
}

pub fn shape_of(declarations: &Declarations, pattern: &Pattern) -> Shape {
    match &pattern.kind {
        PatternKind::Wildcard | PatternKind::Binding(_) => Shape::Wildcard,
        PatternKind::Integer(value) => literal_shape(value.to_string()),
        PatternKind::Text(value) => literal_shape(format!("{value:?}")),
        PatternKind::Boolean(value) => literal_shape(value.to_string()),
        PatternKind::Unit => literal_shape("()".to_string()),
        PatternKind::Constructor {
            constructor,
            fields,
            ..
        } => {
            let Some(definition) = declarations.constructors.get(&constructor.name) else {
                return Shape::Wildcard;
            };
            let arguments = definition
                .info
                .fields
                .iter()
                .map(|field| {
                    fields
                        .iter()
                        .find(|candidate| candidate.name.name == *field)
                        .map_or(Shape::Wildcard, |candidate| {
                            shape_of(declarations, &candidate.pattern)
                        })
                })
                .collect();
            Shape::Constructor {
                name: constructor.name.clone(),
                field_names: definition.info.fields.clone(),
                arguments,
            }
        }
        PatternKind::Positional {
            constructor,
            argument,
        } => Shape::Constructor {
            name: constructor.name.clone(),
            field_names: Vec::new(),
            arguments: vec![shape_of(declarations, argument)],
        },
    }
}

fn literal_shape(name: String) -> Shape {
    Shape::Constructor {
        name,
        field_names: Vec::new(),
        arguments: Vec::new(),
    }
}

fn signatures_of(declarations: &Declarations, value_type: &Type) -> Option<Vec<Signature>> {
    match value_type {
        Type::Bool => Some(vec![
            Signature::nullary("true"),
            Signature::nullary("false"),
        ]),
        Type::Unit => Some(vec![Signature::nullary("()")]),
        Type::Result(value, error) => Some(vec![
            Signature::positional("Ok", value),
            Signature::positional("Err", error),
        ]),
        Type::Named(name) => {
            let names = match declarations.types.get(name)? {
                TypeKind::Record => vec![name.clone()],
                TypeKind::Sum(variants) => variants.clone(),
            };
            Some(
                names
                    .iter()
                    .filter_map(|constructor| declarations.constructors.get(constructor))
                    .map(|definition| Signature {
                        name: definition
                            .info
                            .tag
                            .clone()
                            .unwrap_or_else(|| definition.info.type_name.clone()),
                        field_names: definition.info.fields.clone(),
                        field_types: definition.field_types.clone(),
                    })
                    .collect(),
            )
        }
        _ => None,
    }
}

fn head_name(row: &[Shape]) -> Option<&str> {
    match row.first() {
        Some(Shape::Constructor { name, .. }) => Some(name),
        _ => None,
    }
}

fn specialize(row: &[Shape], signature: &Signature) -> Option<Vec<Shape>> {
    let arity = signature.field_types.len();
    let rest = &row[1..];
    let mut specialized = match &row[0] {
        Shape::Wildcard => vec![Shape::Wildcard; arity],
        Shape::Constructor {
            name, arguments, ..
        } if *name == signature.name => arguments.clone(),
        Shape::Constructor { .. } => return None,
    };
    specialized.extend_from_slice(rest);
    Some(specialized)
}

pub fn find_uncovered(
    declarations: &Declarations,
    rows: Vec<Vec<Shape>>,
    column_types: Vec<Type>,
) -> Option<Vec<Shape>> {
    let Some((first_type, rest_types)) = column_types.split_first() else {
        return rows.is_empty().then(Vec::new);
    };
    let heads: Vec<&str> = rows.iter().filter_map(|row| head_name(row)).collect();
    let signatures = signatures_of(declarations, first_type);
    let complete = signatures.as_ref().is_some_and(|all| {
        all.iter()
            .all(|signature| heads.contains(&signature.name.as_str()))
    });
    if complete {
        for signature in signatures.iter().flatten() {
            let specialized = rows
                .iter()
                .filter_map(|row| specialize(row, signature))
                .collect();
            let mut types = signature.field_types.clone();
            types.extend_from_slice(rest_types);
            if let Some(witness) = find_uncovered(declarations, specialized, types) {
                let arity = signature.field_types.len();
                let mut result = vec![signature.shape(witness[..arity].to_vec())];
                result.extend_from_slice(&witness[arity..]);
                return Some(result);
            }
        }
        return None;
    }
    let defaults = rows
        .iter()
        .filter(|row| row[0] == Shape::Wildcard)
        .map(|row| row[1..].to_vec())
        .collect();
    let mut witness = find_uncovered(declarations, defaults, rest_types.to_vec())?;
    let missing = signatures
        .iter()
        .flatten()
        .find(|signature| !heads.contains(&signature.name.as_str()))
        .map_or(Shape::Wildcard, |signature| {
            signature.shape(vec![Shape::Wildcard; signature.field_types.len()])
        });
    witness.insert(0, missing);
    Some(witness)
}
