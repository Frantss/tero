use crate::resolve::{DefinitionId, ResolvedProgram};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TypeParameterId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InferenceVariable(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    Bool,
    Int,
    Float,
    Decimal,
    String,
    Unit,
    Never,
    NonZero(Box<Type>),
    Array(Box<Type>),
    Map(Box<Type>, Box<Type>),
    Set(Box<Type>),
    Named {
        definition: DefinitionId,
        arguments: Vec<TypeArgument>,
    },
    AnonymousRecord(Vec<(String, Type)>),
    Function(Box<FunctionType>),
    Parameter(TypeParameterId),
    Variable(InferenceVariable),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TypeArgument {
    Type(Type),
    Effects(EffectSet),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionType {
    pub parameters: Vec<Type>,
    pub effects: EffectSet,
    pub result: Type,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct EffectSet {
    pub instances: Vec<EffectInstance>,
    pub variables: Vec<EffectVariable>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffectVariable {
    Parameter(TypeParameterId),
    Inference(InferenceVariable),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EffectInstance {
    pub effect: DefinitionId,
    pub arguments: Vec<TypeArgument>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Constraint {
    None,
    Effects,
    Key,
    Ordered,
    Printable,
    Number,
    Shape(Vec<(String, Type)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeParameterInfo {
    pub id: TypeParameterId,
    pub name: String,
    pub constraint: Constraint,
    pub owner: DefinitionId,
}

impl EffectSet {
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty() && self.variables.is_empty()
    }
}

pub struct TypeNames<'a> {
    pub program: &'a ResolvedProgram,
    pub type_parameters: &'a [TypeParameterInfo],
}

impl TypeNames<'_> {
    pub fn display(&self, value: &Type) -> String {
        self.write_type(value, false)
    }

    pub fn display_effects(&self, set: &EffectSet) -> String {
        self.write_effects(set, false)
    }

    pub fn display_instance(&self, instance: &EffectInstance) -> String {
        self.write_instance(instance, false)
    }

    pub fn key_text(&self, instance: &EffectInstance) -> String {
        self.write_instance(instance, true)
    }

    pub fn type_key_text(&self, value: &Type) -> String {
        self.write_type(value, true)
    }

    pub fn effects_key_text(&self, set: &EffectSet) -> String {
        self.write_effects(set, true)
    }

    fn definition_name(&self, definition: DefinitionId, key: bool) -> String {
        let name = &self.program.definition(definition).name;
        if key && !self.program.is_library(definition) {
            format!("{name}#{}", definition.0)
        } else {
            name.clone()
        }
    }

    fn write_type(&self, value: &Type, key: bool) -> String {
        match value {
            Type::Bool => "Bool".to_string(),
            Type::Int => "Int".to_string(),
            Type::Float => "Float".to_string(),
            Type::Decimal => "Decimal".to_string(),
            Type::String => "String".to_string(),
            Type::Unit => "Unit".to_string(),
            Type::Never => "Never".to_string(),
            Type::NonZero(inner) => format!("NonZero<{}>", self.write_type(inner, key)),
            Type::Array(inner) => format!("Array<{}>", self.write_type(inner, key)),
            Type::Map(map_key, map_value) => format!(
                "Map<{}, {}>",
                self.write_type(map_key, key),
                self.write_type(map_value, key)
            ),
            Type::Set(inner) => format!("Set<{}>", self.write_type(inner, key)),
            Type::Named {
                definition,
                arguments,
            } => {
                let name = self.definition_name(*definition, key);
                self.with_arguments(name, arguments, key)
            }
            Type::AnonymousRecord(fields) => {
                let fields: Vec<String> = fields
                    .iter()
                    .map(|(name, field_type)| {
                        format!("{name}: {}", self.write_type(field_type, key))
                    })
                    .collect();
                format!("{{ {} }}", fields.join(", "))
            }
            Type::Function(function) => {
                let parameters: Vec<String> = function
                    .parameters
                    .iter()
                    .map(|parameter| self.write_type(parameter, key))
                    .collect();
                let needs = if function.effects.is_empty() {
                    String::new()
                } else {
                    format!(" needs {}", self.write_effects(&function.effects, key))
                };
                format!(
                    "({}){needs} -> {}",
                    parameters.join(", "),
                    self.write_type(&function.result, key)
                )
            }
            Type::Parameter(parameter) => self.type_parameters[parameter.0 as usize].name.clone(),
            Type::Variable(_) => "_".to_string(),
        }
    }

    fn with_arguments(&self, name: String, arguments: &[TypeArgument], key: bool) -> String {
        if arguments.is_empty() {
            return name;
        }
        let arguments: Vec<String> = arguments
            .iter()
            .map(|argument| match argument {
                TypeArgument::Type(value) => self.write_type(value, key),
                TypeArgument::Effects(set) => self.write_effects(set, key),
            })
            .collect();
        format!("{name}<{}>", arguments.join(", "))
    }

    fn write_instance(&self, instance: &EffectInstance, key: bool) -> String {
        let name = self.definition_name(instance.effect, key);
        self.with_arguments(name, &instance.arguments, key)
    }

    fn write_effects(&self, set: &EffectSet, key: bool) -> String {
        let mut entries: Vec<String> = set
            .instances
            .iter()
            .map(|instance| self.write_instance(instance, key))
            .collect();
        if key {
            entries.sort();
        }
        entries.extend(set.variables.iter().map(|variable| match variable {
            EffectVariable::Parameter(parameter) => {
                self.type_parameters[parameter.0 as usize].name.clone()
            }
            EffectVariable::Inference(_) => "_".to_string(),
        }));
        format!("[{}]", entries.join(", "))
    }
}
