use std::collections::HashMap;

use crate::check::program::TypeKind;
use crate::check::types::{
    Constraint, EffectInstance, EffectSet, FunctionType, Type, TypeArgument, TypeParameterId,
};
use crate::core::ir;
use crate::resolve::DefinitionId;

use super::{Lowerer, WitnessLocals};

impl<'a> Lowerer<'a> {
    pub(super) fn build_witnesses(
        &mut self,
        parameters: &[TypeParameterId],
    ) -> (
        Vec<ir::Local>,
        Vec<ir::Witness>,
        HashMap<TypeParameterId, WitnessLocals>,
    ) {
        let mut locals = Vec::new();
        let mut witnesses = Vec::new();
        let mut map = HashMap::new();
        for parameter in parameters {
            let information = self.type_parameter(*parameter);
            let name = information.name.clone();
            let constraint = information.constraint.clone();
            let key_relevant = self.checked.key_relevant.contains(parameter);
            let mut entry = WitnessLocals::default();
            if key_relevant {
                let local = self.new_local(format!("type_{name}"), Type::String);
                entry.type_name = Some(local.clone());
                witnesses.push(ir::Witness::TypeName(ir::Key {
                    parts: vec![ir::KeyPart::TypeName(local.id)],
                }));
                locals.push(local);
            }
            match constraint {
                Constraint::Printable => {
                    let local = self.new_local(format!("print_{name}"), printer_type(*parameter));
                    entry.printer = Some(local.clone());
                    witnesses.push(ir::Witness::Printer(ir::Printer::Local(local.id)));
                    locals.push(local);
                }
                Constraint::Ordered => {
                    let local =
                        self.new_local(format!("compare_{name}"), comparator_type(*parameter));
                    entry.comparator = Some(local.clone());
                    witnesses.push(ir::Witness::Comparator(ir::Comparator::Local(local.id)));
                    locals.push(local);
                }
                Constraint::Number => {
                    let local = self.new_local(format!("number_{name}"), Type::Unit);
                    entry.number = Some(local.clone());
                    witnesses.push(ir::Witness::Number(ir::Numeric::Local(local.id)));
                    locals.push(local);
                }
                _ => {}
            }
            map.insert(*parameter, entry);
        }
        (locals, witnesses, map)
    }

    pub(super) fn witnesses_for(
        &mut self,
        parameters: &[TypeParameterId],
        arguments: &[TypeArgument],
    ) -> Vec<ir::Witness> {
        let mut witnesses = Vec::new();
        for (index, parameter) in parameters.iter().enumerate() {
            let argument = arguments
                .get(index)
                .cloned()
                .expect("the checker instantiates every type parameter");
            let information = self.type_parameter(*parameter);
            let constraint = information.constraint.clone();
            if self.checked.key_relevant.contains(parameter) {
                witnesses.push(ir::Witness::TypeName(self.key_of_argument(&argument)));
            }
            match constraint {
                Constraint::Printable => {
                    witnesses.push(ir::Witness::Printer(
                        self.printer_for(&argument_type(&argument)),
                    ));
                }
                Constraint::Ordered => {
                    witnesses.push(ir::Witness::Comparator(
                        self.comparator_for(&argument_type(&argument)),
                    ));
                }
                Constraint::Number => {
                    witnesses.push(ir::Witness::Number(
                        self.numeric_for(&argument_type(&argument)),
                    ));
                }
                _ => {}
            }
        }
        for witness in &witnesses {
            self.record_witness_use(witness);
        }
        witnesses
    }

    pub(super) fn key_of_instance(&self, instance: &EffectInstance) -> ir::Key {
        ir::Key {
            parts: self.key_parts_of_instance(instance),
        }
    }

    pub(super) fn key_of_type(&self, value: &Type) -> ir::Key {
        ir::Key {
            parts: self.key_parts_of_type(value),
        }
    }

    fn key_of_argument(&self, argument: &TypeArgument) -> ir::Key {
        let mut parts = Vec::new();
        self.write_key_argument(&mut parts, argument);
        ir::Key { parts }
    }

    fn key_parts_of_instance(&self, instance: &EffectInstance) -> Vec<ir::KeyPart> {
        let mut parts = Vec::new();
        self.write_key_instance(&mut parts, instance);
        parts
    }

    fn write_key_instance(&self, parts: &mut Vec<ir::KeyPart>, instance: &EffectInstance) {
        push_text(parts, &self.definition_key_name(instance.effect));
        if instance.arguments.is_empty() {
            return;
        }
        push_text(parts, "<");
        for (index, argument) in instance.arguments.iter().enumerate() {
            if index > 0 {
                push_text(parts, ", ");
            }
            self.write_key_argument(parts, argument);
        }
        push_text(parts, ">");
    }

    fn definition_key_name(&self, definition: DefinitionId) -> String {
        self.names().type_key_text(&Type::Named {
            definition,
            arguments: Vec::new(),
        })
    }

    fn key_parts_of_type(&self, value: &Type) -> Vec<ir::KeyPart> {
        let mut parts = Vec::new();
        self.write_key_type(&mut parts, value);
        parts
    }

    fn write_key_type(&self, parts: &mut Vec<ir::KeyPart>, value: &Type) {
        match value {
            Type::Parameter(parameter) => {
                match self
                    .callable
                    .witnesses
                    .get(parameter)
                    .and_then(|entry| entry.type_name.as_ref())
                {
                    Some(local) => parts.push(ir::KeyPart::TypeName(local.id)),
                    None => push_text(parts, &self.names().type_key_text(value)),
                }
            }
            Type::NonZero(inner) => {
                push_text(parts, "NonZero<");
                self.write_key_type(parts, inner);
                push_text(parts, ">");
            }
            Type::Array(inner) => {
                push_text(parts, "Array<");
                self.write_key_type(parts, inner);
                push_text(parts, ">");
            }
            Type::Set(inner) => {
                push_text(parts, "Set<");
                self.write_key_type(parts, inner);
                push_text(parts, ">");
            }
            Type::Map(key, value) => {
                push_text(parts, "Map<");
                self.write_key_type(parts, key);
                push_text(parts, ", ");
                self.write_key_type(parts, value);
                push_text(parts, ">");
            }
            Type::AnonymousRecord(fields) => {
                push_text(parts, "{ ");
                for (index, (name, field_type)) in fields.iter().enumerate() {
                    if index > 0 {
                        push_text(parts, ", ");
                    }
                    push_text(parts, name);
                    push_text(parts, ": ");
                    self.write_key_type(parts, field_type);
                }
                push_text(parts, " }");
            }
            Type::Named {
                definition,
                arguments,
            } if !arguments.is_empty() => {
                push_text(parts, &self.definition_key_name(*definition));
                push_text(parts, "<");
                for (index, argument) in arguments.iter().enumerate() {
                    if index > 0 {
                        push_text(parts, ", ");
                    }
                    self.write_key_argument(parts, argument);
                }
                push_text(parts, ">");
            }
            _ => push_text(parts, &self.names().type_key_text(value)),
        }
    }

    fn write_key_argument(&self, parts: &mut Vec<ir::KeyPart>, argument: &TypeArgument) {
        match argument {
            TypeArgument::Type(value) => self.write_key_type(parts, value),
            TypeArgument::Effects(set) => self.write_key_effects(parts, set),
        }
    }

    fn write_key_effects(&self, parts: &mut Vec<ir::KeyPart>, set: &EffectSet) {
        let variable_is_single_hole = set.instances.is_empty()
            && set.variables.len() == 1
            && match &set.variables[0] {
                crate::check::types::EffectVariable::Parameter(parameter) => self
                    .callable
                    .witnesses
                    .get(parameter)
                    .and_then(|entry| entry.type_name.as_ref())
                    .is_some(),
                crate::check::types::EffectVariable::Inference(_) => false,
            };
        if variable_is_single_hole {
            if let crate::check::types::EffectVariable::Parameter(parameter) = &set.variables[0] {
                let local = self.callable.witnesses[parameter]
                    .type_name
                    .as_ref()
                    .expect("checked above");
                parts.push(ir::KeyPart::TypeName(local.id));
            }
            return;
        }
        let mut instances: Vec<Vec<ir::KeyPart>> = set
            .instances
            .iter()
            .map(|instance| self.key_parts_of_instance(instance))
            .collect();
        instances.sort_by_key(|entry| sortable(entry));
        push_text(parts, "[");
        for (index, entry) in instances.into_iter().enumerate() {
            if index > 0 {
                push_text(parts, ", ");
            }
            parts.extend(entry);
        }
        push_text(parts, "]");
    }

    pub(super) fn printer_for(&mut self, value: &Type) -> ir::Printer {
        match value {
            Type::Bool => ir::Printer::Bool,
            Type::Int => ir::Printer::Int,
            Type::Float => ir::Printer::Float,
            Type::Decimal => ir::Printer::Decimal,
            Type::String => ir::Printer::String,
            Type::Unit | Type::Never => ir::Printer::Unit,
            Type::NonZero(inner) => {
                let inner = (**inner).clone();
                self.printer_for(&inner)
            }
            Type::Named { definition, .. } => {
                if let Some(function) = self.checked.environment.to_string.get(definition).copied()
                {
                    return ir::Printer::Function(self.request_function(function));
                }
                match self.type_kind(*definition) {
                    TypeKind::Brand(inner) => {
                        let inner = inner.clone();
                        self.printer_for(&inner)
                    }
                    _ => panic!("the checker only accepts printable types"),
                }
            }
            Type::Parameter(parameter) => {
                let local = self
                    .callable
                    .witnesses
                    .get(parameter)
                    .and_then(|entry| entry.printer.as_ref())
                    .expect("a printable type parameter has a printer witness")
                    .clone();
                ir::Printer::Local(local.id)
            }
            _ => panic!("the checker only accepts printable types"),
        }
    }

    pub(super) fn comparator_for(&mut self, value: &Type) -> ir::Comparator {
        match value {
            Type::Int | Type::Never => ir::Comparator::Int,
            Type::Float => ir::Comparator::Float,
            Type::Decimal => ir::Comparator::Decimal,
            Type::String => ir::Comparator::String,
            Type::NonZero(inner) => {
                let inner = (**inner).clone();
                self.comparator_for(&inner)
            }
            Type::AnonymousRecord(fields) => {
                let fields = fields.clone();
                ir::Comparator::Fields(
                    fields
                        .iter()
                        .map(|(name, field_type)| (name.clone(), self.comparator_for(field_type)))
                        .collect(),
                )
            }
            Type::Named {
                definition,
                arguments,
            } => {
                if self.is_descending(*definition) {
                    let inner = match arguments.first() {
                        Some(TypeArgument::Type(inner)) => inner.clone(),
                        _ => panic!("Descending takes one type argument"),
                    };
                    return ir::Comparator::Descending(Box::new(self.comparator_for(&inner)));
                }
                match self.type_kind(*definition) {
                    TypeKind::Brand(inner) => {
                        let inner = inner.clone();
                        self.comparator_for(&inner)
                    }
                    _ => panic!("the checker only accepts ordered types"),
                }
            }
            Type::Parameter(parameter) => {
                let local = self
                    .callable
                    .witnesses
                    .get(parameter)
                    .and_then(|entry| entry.comparator.as_ref())
                    .expect("an ordered type parameter has a comparator witness")
                    .clone();
                ir::Comparator::Local(local.id)
            }
            _ => panic!("the checker only accepts ordered types"),
        }
    }

    pub(super) fn numeric_for(&mut self, value: &Type) -> ir::Numeric {
        match value {
            Type::Int | Type::Never => ir::Numeric::Int,
            Type::Float => ir::Numeric::Float,
            Type::Decimal => ir::Numeric::Decimal,
            Type::NonZero(inner) => {
                let inner = (**inner).clone();
                self.numeric_for(&inner)
            }
            Type::Named { definition, .. } => match self.type_kind(*definition) {
                TypeKind::Brand(inner) => {
                    let inner = inner.clone();
                    self.numeric_for(&inner)
                }
                _ => panic!("the checker only accepts number types"),
            },
            Type::Parameter(parameter) => {
                let local = self
                    .callable
                    .witnesses
                    .get(parameter)
                    .and_then(|entry| entry.number.as_ref())
                    .expect("a number type parameter has a numeric witness")
                    .clone();
                ir::Numeric::Local(local.id)
            }
            _ => panic!("the checker only accepts number types"),
        }
    }

    pub(super) fn record_witness_use(&mut self, witness: &ir::Witness) {
        match witness {
            ir::Witness::TypeName(key) => self.record_key_use(key),
            ir::Witness::Printer(printer) => self.record_printer_use(printer),
            ir::Witness::Comparator(comparator) => self.record_comparator_use(comparator),
            ir::Witness::Number(numeric) => self.record_numeric_use(numeric),
        }
    }

    pub(super) fn record_key_use(&mut self, key: &ir::Key) {
        for part in &key.parts {
            if let ir::KeyPart::TypeName(id) = part {
                self.use_local(*id);
            }
        }
    }

    pub(super) fn record_printer_use(&mut self, printer: &ir::Printer) {
        if let ir::Printer::Local(id) = printer {
            self.use_local(*id);
        }
    }

    fn record_comparator_use(&mut self, comparator: &ir::Comparator) {
        match comparator {
            ir::Comparator::Local(id) => self.use_local(*id),
            ir::Comparator::Descending(inner) => self.record_comparator_use(inner),
            ir::Comparator::Fields(fields) => {
                for (_, field) in fields {
                    self.record_comparator_use(field);
                }
            }
            _ => {}
        }
    }

    fn record_numeric_use(&mut self, numeric: &ir::Numeric) {
        if let ir::Numeric::Local(id) = numeric {
            self.use_local(*id);
        }
    }
}

fn argument_type(argument: &TypeArgument) -> Type {
    match argument {
        TypeArgument::Type(value) => value.clone(),
        TypeArgument::Effects(_) => Type::Unit,
    }
}

fn printer_type(parameter: TypeParameterId) -> Type {
    Type::Function(Box::new(FunctionType {
        parameters: vec![Type::Parameter(parameter)],
        effects: EffectSet::default(),
        result: Type::String,
    }))
}

fn comparator_type(parameter: TypeParameterId) -> Type {
    Type::Function(Box::new(FunctionType {
        parameters: vec![Type::Parameter(parameter), Type::Parameter(parameter)],
        effects: EffectSet::default(),
        result: Type::Int,
    }))
}

fn push_text(parts: &mut Vec<ir::KeyPart>, text: &str) {
    if text.is_empty() {
        return;
    }
    match parts.last_mut() {
        Some(ir::KeyPart::Text(existing)) => existing.push_str(text),
        _ => parts.push(ir::KeyPart::Text(text.to_string())),
    }
}

fn sortable(parts: &[ir::KeyPart]) -> String {
    parts
        .iter()
        .map(|part| match part {
            ir::KeyPart::Text(text) => text.clone(),
            ir::KeyPart::TypeName(_) => "\u{0}".to_string(),
        })
        .collect()
}
