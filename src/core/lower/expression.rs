use crate::check::program::{Reference, TypeKind, VariantPayloadType};
use crate::check::types::{Type, TypeArgument};
use crate::core::ir;
use crate::resolve::{DefinitionId, DefinitionKind};
use crate::syntax::ast;

use super::Lowerer;
use super::patterns::{decimal_atom, normalize_float, normalize_integer};
use super::types::effects_present;

impl<'a> Lowerer<'a> {
    pub(super) fn lower_value(
        &mut self,
        expression: &'a ast::Expression,
        out: &mut Vec<ir::Statement>,
        tail: bool,
    ) -> ir::Value {
        match &expression.kind {
            ast::ExpressionKind::Integer(text) => {
                ir::Value::Atom(ir::Atom::Int(normalize_integer(text)))
            }
            ast::ExpressionKind::Float(text) => {
                ir::Value::Atom(ir::Atom::Float(normalize_float(text)))
            }
            ast::ExpressionKind::Decimal(text) => ir::Value::Atom(decimal_atom(text)),
            ast::ExpressionKind::Boolean(value) => ir::Value::Atom(ir::Atom::Bool(*value)),
            ast::ExpressionKind::Unit => ir::Value::Atom(ir::Atom::Unit),
            ast::ExpressionKind::String(parts) => self.lower_string(parts, out),
            ast::ExpressionKind::Name(_)
            | ast::ExpressionKind::Constructor(_)
            | ast::ExpressionKind::Qualified { .. } => self.lower_reference(expression),
            ast::ExpressionKind::Field { record, field } => self.lower_field(record, field, out),
            ast::ExpressionKind::Call { arguments, .. } => {
                self.lower_call(expression, arguments, out, tail)
            }
            ast::ExpressionKind::Record { name, fields } => {
                self.lower_record(expression, name.is_some(), fields, out)
            }
            ast::ExpressionKind::Array(elements) => self.lower_array(elements, out),
            ast::ExpressionKind::Map(elements) => self.lower_map(elements, out),
            ast::ExpressionKind::Set(elements) => self.lower_set(elements, out),
            ast::ExpressionKind::Unary { operator, operand } => {
                self.lower_unary(*operator, operand, out)
            }
            ast::ExpressionKind::Binary {
                operator,
                left,
                right,
            } => self.lower_binary(*operator, left, right, out),
            ast::ExpressionKind::Pipe { head, steps } => self.lower_pipe(head, steps, out, tail),
            ast::ExpressionKind::Lambda(lambda) => self.lower_lambda(expression, lambda),
            ast::ExpressionKind::Match { scrutinees, arms } => {
                self.lower_match(scrutinees, arms, out, tail)
            }
            ast::ExpressionKind::With { handlers, body } => {
                self.lower_with_expression(expression, handlers, body, out)
            }
            ast::ExpressionKind::Abort(value) => {
                let value = self.lower_atom(value, out, false);
                ir::Value::Abort {
                    marker: self
                        .callable
                        .marker
                        .expect("abort is only allowed in a handler operation"),
                    value,
                }
            }
            ast::ExpressionKind::Then { state, action } => {
                let state = self.lower_atom(state, out, false);
                let action = self.lower_atom(action, out, false);
                ir::Value::Then { state, action }
            }
        }
    }

    pub(super) fn lower_atom(
        &mut self,
        expression: &'a ast::Expression,
        out: &mut Vec<ir::Statement>,
        tail: bool,
    ) -> ir::Atom {
        let value = self.lower_value(expression, out, tail);
        self.materialize(value, expression.id, out)
    }

    pub(super) fn materialize(
        &mut self,
        value: ir::Value,
        node: crate::syntax::ast::NodeId,
        out: &mut Vec<ir::Statement>,
    ) -> ir::Atom {
        let name = if self.type_of(node) == Type::Bool {
            "test"
        } else {
            "value"
        };
        self.materialize_named(value, node, name, out)
    }

    pub(super) fn materialize_named(
        &mut self,
        value: ir::Value,
        node: crate::syntax::ast::NodeId,
        name: &str,
        out: &mut Vec<ir::Statement>,
    ) -> ir::Atom {
        match value {
            ir::Value::Atom(atom) => atom,
            other => {
                let value_type = self.type_of(node);
                self.let_temp(out, name, value_type, other)
            }
        }
    }

    fn lower_string(
        &mut self,
        parts: &'a [ast::StringPart],
        out: &mut Vec<ir::Statement>,
    ) -> ir::Value {
        if parts
            .iter()
            .all(|part| matches!(part, ast::StringPart::Literal(_)))
        {
            let text = parts
                .iter()
                .map(|part| match part {
                    ast::StringPart::Literal(text) => text.as_str(),
                    ast::StringPart::Interpolation(_) => "",
                })
                .collect();
            return ir::Value::Atom(ir::Atom::String(text));
        }
        let mut lowered = Vec::new();
        for part in parts {
            match part {
                ast::StringPart::Literal(text) => {
                    lowered.push(ir::InterpolationPart::Literal(text.clone()));
                }
                ast::StringPart::Interpolation(expression) => {
                    let value = self.lower_atom(expression, out, false);
                    let value_type = self.type_of(expression.id);
                    let printer = self.printer_for(&value_type);
                    self.record_printer_use(&printer);
                    lowered.push(ir::InterpolationPart::Value { value, printer });
                }
            }
        }
        ir::Value::Interpolate { parts: lowered }
    }

    fn lower_reference(&mut self, expression: &'a ast::Expression) -> ir::Value {
        match self.checked.references.get(&expression.id).cloned() {
            Some(Reference::Local(binder)) => ir::Value::Atom(self.binding_atom(binder)),
            Some(Reference::Definition(definition)) => {
                self.definition_value(definition, expression.id)
            }
            _ => panic!("every name has a reference"),
        }
    }

    fn definition_value(
        &mut self,
        definition: DefinitionId,
        node: crate::syntax::ast::NodeId,
    ) -> ir::Value {
        match self.checked.program.definition(definition).kind {
            DefinitionKind::Function { .. } => self.function_value(definition, node),
            DefinitionKind::Variant { .. } => ir::Value::Variant {
                tag: self.variant_index(definition),
                fields: Vec::new(),
            },
            _ => panic!("only functions and payload-less variants are values"),
        }
    }

    fn lower_field(
        &mut self,
        record: &'a ast::Expression,
        field: &'a ast::Identifier,
        out: &mut Vec<ir::Statement>,
    ) -> ir::Value {
        let record_atom = self.lower_atom(record, out, false);
        let record_type = self.type_of(record.id);
        if field.name == "value" && self.erases(&record_type) {
            return ir::Value::Atom(record_atom);
        }
        ir::Value::Field {
            record: record_atom,
            field: field.name.clone(),
        }
    }

    fn lower_call(
        &mut self,
        expression: &'a ast::Expression,
        arguments: &'a [ast::Expression],
        out: &mut Vec<ir::Statement>,
        tail: bool,
    ) -> ir::Value {
        if matches!(
            self.checked.references.get(&expression.id),
            Some(Reference::TaskJoin)
        ) {
            let record = arguments.first().expect("Task.join takes one record");
            return self.lower_task_join(expression.id, record, out);
        }
        let atoms = arguments
            .iter()
            .map(|argument| self.lower_atom(argument, out, false))
            .collect::<Vec<_>>();
        if let Some(operation) = self.checked.operations.get(&expression.id).cloned() {
            return self.lower_operation(expression.id, &operation, atoms);
        }
        match self.checked.references.get(&expression.id).cloned() {
            Some(Reference::Local(binder)) => {
                let callee = self.binding_atom(binder);
                ir::Value::Call {
                    callee: ir::Callee::Value(callee),
                    evidence: self.callable.evidence,
                    witnesses: Vec::new(),
                    arguments: atoms,
                }
            }
            Some(Reference::Definition(definition)) => {
                self.lower_defined_call(expression.id, definition, atoms, tail)
            }
            _ => panic!("every call has a reference"),
        }
    }

    fn lower_defined_call(
        &mut self,
        node: crate::syntax::ast::NodeId,
        definition: DefinitionId,
        arguments: Vec<ir::Atom>,
        tail: bool,
    ) -> ir::Value {
        match self.checked.program.definition(definition).kind {
            DefinitionKind::Function { .. } => {
                self.lower_function_call(node, definition, arguments, tail)
            }
            DefinitionKind::Variant { index, .. } => match arguments.into_iter().next() {
                Some(argument) => ir::Value::Variant {
                    tag: index,
                    fields: vec![("value".to_string(), argument)],
                },
                None => ir::Value::Variant {
                    tag: index,
                    fields: Vec::new(),
                },
            },
            DefinitionKind::Type(_) => match self.type_kind(definition) {
                TypeKind::Brand(_) => ir::Value::Atom(
                    arguments
                        .into_iter()
                        .next()
                        .expect("a brand constructor takes one value"),
                ),
                _ => panic!("a record is built with braces"),
            },
            _ => panic!("only functions and constructors are called"),
        }
    }

    fn lower_function_call(
        &mut self,
        node: crate::syntax::ast::NodeId,
        definition: DefinitionId,
        arguments: Vec<ir::Atom>,
        tail: bool,
    ) -> ir::Value {
        let checked = self.checked;
        let signature = checked
            .environment
            .functions
            .get(&definition)
            .expect("every function is in the environment");
        let type_parameters = signature.type_parameters.clone();
        let native = signature.native;
        let effects = signature.effects.clone();
        let instantiations = checked
            .instantiations
            .get(&node)
            .cloned()
            .unwrap_or_default();
        let witnesses = self.witnesses_for(&type_parameters, &instantiations);
        if !native
            && tail
            && self.callable.tail_definition == Some(definition)
            && witnesses == self.callable.tail_witnesses
        {
            self.callable.loops = true;
            return ir::Value::Restart { arguments };
        }
        let callee = if native {
            ir::Callee::Native {
                name: checked.program.definition(definition).name.clone(),
                waits: effects_present(&effects, &type_parameters, &instantiations),
            }
        } else {
            ir::Callee::Function(self.request_function(definition))
        };
        ir::Value::Call {
            callee,
            evidence: self.callable.evidence,
            witnesses,
            arguments,
        }
    }

    fn lower_operation(
        &mut self,
        node: crate::syntax::ast::NodeId,
        operation: &crate::check::program::OperationUse,
        arguments: Vec<ir::Atom>,
    ) -> ir::Value {
        let effect = operation.instance.effect;
        let signature = self
            .checked
            .environment
            .effects
            .get(&effect)
            .expect("every effect is in the environment")
            .operations
            .get(operation.operation as usize)
            .expect("every operation use names an operation")
            .clone();
        let instantiations = self
            .checked
            .instantiations
            .get(&node)
            .cloned()
            .unwrap_or_default();
        let witnesses = self.witnesses_for(&signature.type_parameters, &instantiations);
        let key = self.key_of_instance(&operation.instance);
        self.record_key_use(&key);
        let evidence = self
            .callable
            .evidence
            .expect("an operation runs in waiting code");
        ir::Value::Perform {
            evidence,
            key,
            operation: signature.name.clone(),
            passes_evidence: !signature.effects.is_empty(),
            witnesses,
            arguments,
        }
    }

    fn lower_step(
        &mut self,
        step: &'a ast::PipeStep,
        arguments: Vec<ir::Atom>,
        tail: bool,
    ) -> ir::Value {
        if let Some(operation) = self.checked.operations.get(&step.id).cloned() {
            return self.lower_operation(step.id, &operation, arguments);
        }
        match self.checked.references.get(&step.id).cloned() {
            Some(Reference::Local(binder)) => {
                let callee = self.binding_atom(binder);
                ir::Value::Call {
                    callee: ir::Callee::Value(callee),
                    evidence: self.callable.evidence,
                    witnesses: Vec::new(),
                    arguments,
                }
            }
            Some(Reference::Definition(definition)) => {
                self.lower_defined_call(step.id, definition, arguments, tail)
            }
            _ => panic!("a pipe step calls a function or an operation"),
        }
    }

    fn lower_pipe(
        &mut self,
        head: &'a ast::Expression,
        steps: &'a [ast::PipeStep],
        out: &mut Vec<ir::Statement>,
        tail: bool,
    ) -> ir::Value {
        let mut atom = if matches!(
            steps
                .first()
                .map(|step| self.checked.references.get(&step.id)),
            Some(Some(Reference::TaskJoin))
        ) {
            None
        } else {
            Some(self.lower_atom(head, out, false))
        };
        let last = steps.len().saturating_sub(1);
        for (index, step) in steps.iter().enumerate() {
            if matches!(
                self.checked.references.get(&step.id),
                Some(Reference::TaskJoin)
            ) {
                if index != 0 || !step.arguments.is_empty() {
                    panic!("Task.join takes one record literal");
                }
                let value = self.lower_task_join(step.id, head, out);
                atom = Some(self.materialize_named(value, step.id, "value", out));
                continue;
            }
            let mut arguments = vec![atom.take().expect("a pipe starts with its head")];
            for argument in &step.arguments {
                arguments.push(self.lower_atom(argument, out, false));
            }
            let value = self.lower_step(step, arguments, tail && index == last);
            atom = Some(self.materialize_named(value, step.id, "value", out));
        }
        ir::Value::Atom(atom.expect("a pipe has at least one step"))
    }

    fn lower_array(
        &mut self,
        elements: &'a [ast::Element],
        out: &mut Vec<ir::Statement>,
    ) -> ir::Value {
        let mut lowered = Vec::new();
        for element in elements {
            match element {
                ast::Element::Item(expression) => {
                    lowered.push(ir::Element::Item(self.lower_atom(expression, out, false)))
                }
                ast::Element::Spread(expression) => {
                    lowered.push(ir::Element::Spread(self.lower_atom(expression, out, false)))
                }
            }
        }
        ir::Value::Array { elements: lowered }
    }

    fn lower_set(
        &mut self,
        elements: &'a [ast::Element],
        out: &mut Vec<ir::Statement>,
    ) -> ir::Value {
        let mut lowered = Vec::new();
        for element in elements {
            match element {
                ast::Element::Item(expression) => {
                    lowered.push(ir::Element::Item(self.lower_atom(expression, out, false)))
                }
                ast::Element::Spread(expression) => {
                    lowered.push(ir::Element::Spread(self.lower_atom(expression, out, false)))
                }
            }
        }
        ir::Value::Set { elements: lowered }
    }

    fn lower_map(
        &mut self,
        elements: &'a [ast::MapElement],
        out: &mut Vec<ir::Statement>,
    ) -> ir::Value {
        let mut parts = Vec::new();
        for element in elements {
            match element {
                ast::MapElement::Entry { key, value } => {
                    let key = self.lower_atom(key, out, false);
                    let value = self.lower_atom(value, out, false);
                    parts.push(ir::MapPart::Entry(key, value));
                }
                ast::MapElement::Spread(expression) => {
                    parts.push(ir::MapPart::Spread(self.lower_atom(expression, out, false)));
                }
            }
        }
        ir::Value::Map { parts }
    }

    fn lower_record(
        &mut self,
        expression: &'a ast::Expression,
        named: bool,
        fields: &'a [ast::FieldInitializer],
        out: &mut Vec<ir::Statement>,
    ) -> ir::Value {
        let mut spread = None;
        let mut written: Vec<(String, ir::Atom)> = Vec::new();
        for field in fields {
            match field {
                ast::FieldInitializer::Spread(value) => {
                    spread = Some(self.lower_atom(value, out, false));
                }
                ast::FieldInitializer::Field { name, value } => {
                    let atom = self.lower_atom(value, out, false);
                    written.push((name.name.clone(), atom));
                }
            }
        }
        let record_type = self.type_of(expression.id);
        let anonymous_fields = match &record_type {
            Type::AnonymousRecord(fields) => Some(fields.clone()),
            _ => None,
        };
        let (tag, field_names, definition, variant) = if named {
            let definition = self.reference_definition(expression.id);
            match self.checked.program.definition(definition).kind {
                DefinitionKind::Variant { index, .. } => (
                    Some(index),
                    self.variant_field_names(definition),
                    Some(definition),
                    true,
                ),
                DefinitionKind::Type(_) => (
                    None,
                    self.record_fields(definition)
                        .into_iter()
                        .map(|(name, _)| name)
                        .collect(),
                    Some(definition),
                    false,
                ),
                _ => panic!("a record literal names a record or a variant"),
            }
        } else {
            (
                None,
                match &anonymous_fields {
                    Some(fields) => fields.iter().map(|(name, _)| name.clone()).collect(),
                    None => written.iter().map(|(name, _)| name.clone()).collect(),
                },
                None,
                false,
            )
        };
        let mut lowered = Vec::new();
        for field_name in field_names {
            let atom = match written.iter().find(|(name, _)| name == &field_name) {
                Some((_, atom)) => atom.clone(),
                None => {
                    let spread = spread
                        .clone()
                        .expect("the checker requires a spread for every missing field");
                    let value = ir::Value::Field {
                        record: spread,
                        field: field_name.clone(),
                    };
                    let field_type = match definition {
                        Some(definition) => {
                            self.declared_field_type(definition, variant, &field_name)
                        }
                        None => self.field_type_of(&record_type, &field_name),
                    };
                    self.let_temp(out, "field", field_type, value)
                }
            };
            lowered.push((field_name, atom));
        }
        match tag {
            Some(tag) => ir::Value::Variant {
                tag,
                fields: lowered,
            },
            None => ir::Value::Record { fields: lowered },
        }
    }

    fn declared_field_type(&self, definition: DefinitionId, variant: bool, field: &str) -> Type {
        if variant {
            match self.variant_payload(definition) {
                VariantPayloadType::Fields(fields) => fields
                    .iter()
                    .find(|(name, _)| name == field)
                    .map(|(_, value)| value.clone())
                    .unwrap_or(Type::Unit),
                _ => Type::Unit,
            }
        } else {
            self.record_fields(definition)
                .into_iter()
                .find(|(name, _)| name == field)
                .map(|(_, value)| value)
                .unwrap_or(Type::Unit)
        }
    }

    fn lower_unary(
        &mut self,
        operator: ast::UnaryOperator,
        operand: &'a ast::Expression,
        out: &mut Vec<ir::Statement>,
    ) -> ir::Value {
        let atom = self.lower_atom(operand, out, false);
        match operator {
            ast::UnaryOperator::Not => ir::Value::Unary {
                operator: ir::UnaryOperator::Not,
                operand: atom,
            },
            ast::UnaryOperator::Negate => {
                let operand_type = self.type_of(operand.id);
                let operator = match self.representation(&operand_type) {
                    Type::Int => ir::UnaryOperator::IntNegate,
                    Type::Float => ir::UnaryOperator::FloatNegate,
                    Type::Decimal => ir::UnaryOperator::DecimalNegate,
                    _ => panic!("negation takes Int, Float or Decimal"),
                };
                ir::Value::Unary {
                    operator,
                    operand: atom,
                }
            }
        }
    }

    fn lower_binary(
        &mut self,
        operator: ast::BinaryOperator,
        left: &'a ast::Expression,
        right: &'a ast::Expression,
        out: &mut Vec<ir::Statement>,
    ) -> ir::Value {
        if matches!(operator, ast::BinaryOperator::And | ast::BinaryOperator::Or) {
            let left = self.lower_atom(left, out, false);
            let mut statements = Vec::new();
            let right = self.lower_atom(right, &mut statements, false);
            let right = ir::Block {
                statements,
                result: right,
            };
            return if operator == ast::BinaryOperator::And {
                ir::Value::And { left, right }
            } else {
                ir::Value::Or { left, right }
            };
        }
        let left_type = self.type_of(left.id);
        let left = self.lower_atom(left, out, false);
        let right = self.lower_atom(right, out, false);
        let operator = match operator {
            ast::BinaryOperator::Add
            | ast::BinaryOperator::Subtract
            | ast::BinaryOperator::Multiply
            | ast::BinaryOperator::Divide => {
                arithmetic_operator(operator, self.representation(&left_type))
            }
            ast::BinaryOperator::Equal => ir::BinaryOperator::Equal(self.equality(&left_type)),
            ast::BinaryOperator::NotEqual => {
                ir::BinaryOperator::NotEqual(self.equality(&left_type))
            }
            ast::BinaryOperator::Less => {
                ir::BinaryOperator::Compare(self.comparison(&left_type), ir::Ordering::Less)
            }
            ast::BinaryOperator::LessEqual => {
                ir::BinaryOperator::Compare(self.comparison(&left_type), ir::Ordering::LessEqual)
            }
            ast::BinaryOperator::Greater => {
                ir::BinaryOperator::Compare(self.comparison(&left_type), ir::Ordering::Greater)
            }
            ast::BinaryOperator::GreaterEqual => {
                ir::BinaryOperator::Compare(self.comparison(&left_type), ir::Ordering::GreaterEqual)
            }
            ast::BinaryOperator::And | ast::BinaryOperator::Or => {
                panic!("logical operators stop early")
            }
        };
        ir::Value::Binary {
            operator,
            left,
            right,
        }
    }

    fn lower_task_join(
        &mut self,
        result_node: crate::syntax::ast::NodeId,
        record: &'a ast::Expression,
        out: &mut Vec<ir::Statement>,
    ) -> ir::Value {
        let fields = match &record.kind {
            ast::ExpressionKind::Record { fields, .. } => fields,
            _ => panic!("Task.join takes a record literal"),
        };
        let mut names = Vec::new();
        let mut atoms = Vec::new();
        let mut action_types = Vec::new();
        for field in fields {
            match field {
                ast::FieldInitializer::Field { name, value } => {
                    names.push(name.name.clone());
                    atoms.push(self.lower_atom(value, out, false));
                    action_types.push(self.type_of(value.id));
                }
                ast::FieldInitializer::Spread(_) => {
                    panic!("Task.join takes a record literal of actions")
                }
            }
        }
        let action_type = action_types.first().cloned().unwrap_or(Type::Unit);
        let actions = ir::Value::Array {
            elements: atoms.into_iter().map(ir::Element::Item).collect(),
        };
        let actions = self.let_temp(out, "actions", Type::Array(Box::new(action_type)), actions);
        let shared_failure = shared_failure(self.checked, &action_types);
        let witness = ir::Witness::TypeName(self.key_of_type(&shared_failure));
        self.record_witness_use(&witness);
        let evidence = self
            .callable
            .evidence
            .expect("Task.join runs in waiting code");
        let perform = ir::Value::Perform {
            evidence,
            key: ir::Key {
                parts: vec![ir::KeyPart::Text("Task".to_string())],
            },
            operation: "all".to_string(),
            passes_evidence: true,
            witnesses: vec![witness],
            arguments: vec![actions],
        };
        let result_type = common_result(&action_types).unwrap_or(Type::Unit);
        let results = self.let_temp(out, "results", Type::Array(Box::new(result_type)), perform);
        let mut fields_out = Vec::new();
        for (index, name) in names.into_iter().enumerate() {
            let element = ir::Value::ArrayElement {
                array: results.clone(),
                index: index as u32,
            };
            let field_type = function_result(&action_types[index]).unwrap_or(Type::Unit);
            let local = self.new_local(name.clone(), field_type);
            out.push(ir::Statement::Let {
                local: local.clone(),
                value: element,
            });
            fields_out.push((name, ir::Atom::Local(local.id)));
        }
        let record_type = self.type_of(result_node);
        let local = self.new_local("loaded", record_type);
        out.push(ir::Statement::Let {
            local: local.clone(),
            value: ir::Value::Record { fields: fields_out },
        });
        ir::Value::Atom(ir::Atom::Local(local.id))
    }
}

fn arithmetic_operator(operator: ast::BinaryOperator, value: &Type) -> ir::BinaryOperator {
    match (operator, value) {
        (ast::BinaryOperator::Add, Type::Int) => ir::BinaryOperator::IntAdd,
        (ast::BinaryOperator::Add, Type::Float) => ir::BinaryOperator::FloatAdd,
        (ast::BinaryOperator::Add, Type::Decimal) => ir::BinaryOperator::DecimalAdd,
        (ast::BinaryOperator::Subtract, Type::Int) => ir::BinaryOperator::IntSubtract,
        (ast::BinaryOperator::Subtract, Type::Float) => ir::BinaryOperator::FloatSubtract,
        (ast::BinaryOperator::Subtract, Type::Decimal) => ir::BinaryOperator::DecimalSubtract,
        (ast::BinaryOperator::Multiply, Type::Int) => ir::BinaryOperator::IntMultiply,
        (ast::BinaryOperator::Multiply, Type::Float) => ir::BinaryOperator::FloatMultiply,
        (ast::BinaryOperator::Multiply, Type::Decimal) => ir::BinaryOperator::DecimalMultiply,
        (ast::BinaryOperator::Divide, Type::Int) => ir::BinaryOperator::IntDivide,
        (ast::BinaryOperator::Divide, Type::Float) => ir::BinaryOperator::FloatDivide,
        (ast::BinaryOperator::Divide, Type::Decimal) => ir::BinaryOperator::DecimalDivide,
        _ => panic!("arithmetic takes Int, Float or Decimal"),
    }
}

fn shared_failure(checked: &crate::check::program::CheckedProgram, action_types: &[Type]) -> Type {
    for action_type in action_types {
        if let Type::Function(function) = action_type {
            for instance in &function.effects.instances {
                if checked.program.definition(instance.effect).name != "Fail" {
                    continue;
                }
                if let Some(TypeArgument::Type(error)) = instance.arguments.first() {
                    return error.clone();
                }
            }
        }
    }
    Type::Never
}

fn function_result(action_type: &Type) -> Option<Type> {
    match action_type {
        Type::Function(function) => Some(function.result.clone()),
        _ => None,
    }
}

fn common_result(action_types: &[Type]) -> Option<Type> {
    let mut results = action_types.iter().filter_map(function_result);
    let first = results.next()?;
    if results.all(|result| result == first) {
        Some(first)
    } else {
        None
    }
}
