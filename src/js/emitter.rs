use crate::core::ir::{
    Atom, Block, EvidenceId, Function, Handler, HandlerOperation, HandlerReference,
    InterpolationPart, Local, Statement, Value,
};
use crate::syntax::ast::BinaryOperator;

use super::literal::text_literal;
use super::names::{LocalNames, javascript_name};

pub struct Emitter<'names> {
    names: &'names LocalNames,
    output: String,
    depth: usize,
    next_label: u32,
    next_marker: u32,
}

fn evidence_name(evidence: EvidenceId) -> String {
    format!("$evidence{}", evidence.0)
}

fn parameter_list(leading: Vec<String>, locals: &[Local]) -> String {
    leading
        .into_iter()
        .chain(locals.iter().map(javascript_name))
        .collect::<Vec<_>>()
        .join(", ")
}

impl<'names> Emitter<'names> {
    pub fn new(names: &'names LocalNames) -> Self {
        Emitter {
            names,
            output: String::new(),
            depth: 0,
            next_label: 1,
            next_marker: 1,
        }
    }

    pub fn finish(self) -> String {
        self.output
    }

    pub fn blank_line(&mut self) {
        self.output.push('\n');
    }

    pub fn line(&mut self, text: &str) {
        for _ in 0..self.depth {
            self.output.push_str("  ");
        }
        self.output.push_str(text);
        self.output.push('\n');
    }

    pub fn function(&mut self, function: &Function) {
        let parameters =
            parameter_list(vec![evidence_name(function.evidence)], &function.parameters);
        self.line(&format!(
            "function $function_{}({parameters}) {{",
            function.name
        ));
        self.indented(|emitter| emitter.returning_block(&function.body));
        self.line("}");
    }

    pub fn handler(&mut self, handler: &Handler) {
        let parameters = parameter_list(
            vec![evidence_name(handler.evidence), "$abort".to_string()],
            &handler.parameters,
        );
        self.line(&format!(
            "function $handler_{}({parameters}) {{",
            handler.name
        ));
        self.indented(|emitter| {
            emitter.line("return {");
            emitter.indented(|emitter| {
                for operation in &handler.operations {
                    emitter.operation(operation);
                }
            });
            emitter.line("};");
        });
        self.line("}");
    }

    fn operation(&mut self, operation: &HandlerOperation) {
        let parameters = parameter_list(Vec::new(), &operation.parameters);
        self.line(&format!("{}: ({parameters}) => {{", operation.name));
        self.indented(|emitter| emitter.returning_block(&operation.body));
        self.line("},");
    }

    fn indented(&mut self, body: impl FnOnce(&mut Self)) {
        self.depth += 1;
        body(self);
        self.depth -= 1;
    }

    fn returning_block(&mut self, block: &Block) {
        self.statements(&block.statements, None);
        let result = self.atom(&block.result);
        self.line(&format!("return {result};"));
    }

    fn assigning_block(&mut self, block: &Block, target: &str) {
        self.statements(&block.statements, None);
        let result = self.atom(&block.result);
        self.line(&format!("{target} = {result};"));
    }

    fn statements(&mut self, statements: &[Statement], failed_check_label: Option<&str>) {
        for statement in statements {
            match statement {
                Statement::Let { local, value } => self.binding(local, value),
                Statement::Check { condition } => {
                    let condition = self.atom(condition);
                    match failed_check_label {
                        Some(label) => self.line(&format!("if (!{condition}) break {label};")),
                        None => self.line(&format!("if (!{condition}) runtime.unreachable();")),
                    }
                }
            }
        }
    }

    fn binding(&mut self, local: &Local, value: &Value) {
        let name = javascript_name(local);
        match value {
            Value::Provide {
                evidence,
                effect,
                handler,
                arguments,
                inner_evidence,
                body,
            } => {
                self.line(&format!("let {name};"));
                self.provide(
                    &name,
                    *evidence,
                    effect,
                    handler,
                    arguments,
                    *inner_evidence,
                    body,
                );
            }
            Value::Match { arms } => {
                self.line(&format!("let {name};"));
                self.match_arms(&name, arms);
            }
            simple => {
                let expression = self.simple_value(simple);
                self.line(&format!("const {name} = {expression};"));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn provide(
        &mut self,
        target: &str,
        evidence: EvidenceId,
        effect: &str,
        handler: &HandlerReference,
        arguments: &[Atom],
        inner_evidence: EvidenceId,
        body: &Block,
    ) {
        let marker = format!("$marker{}", self.next_marker);
        self.next_marker += 1;
        let inner = evidence_name(inner_evidence);
        let outer = evidence_name(evidence);
        let handler_name = match handler {
            HandlerReference::Declared(name) => format!("$handler_{name}"),
            HandlerReference::Builtin(name) => format!("runtime.handlers.{name}"),
        };
        let mut handler_arguments = vec![outer.clone(), marker.clone()];
        handler_arguments.extend(arguments.iter().map(|argument| self.atom(argument)));
        let effect_key = text_literal(effect);
        self.line("{");
        self.indented(|emitter| {
            emitter.line(&format!("const {marker} = runtime.newMarker();"));
            emitter.line(&format!(
                "const {inner} = runtime.extend({outer}, {effect_key}, {handler_name}({}));",
                handler_arguments.join(", ")
            ));
            emitter.line("try {");
            emitter.indented(|emitter| emitter.assigning_block(body, target));
            emitter.line("} catch ($error) {");
            emitter.indented(|emitter| {
                emitter.line(&format!("{target} = runtime.catchAbort($error, {marker});"));
            });
            emitter.line("}");
        });
        self.line("}");
    }

    fn match_arms(&mut self, target: &str, arms: &[Block]) {
        let match_label = self.fresh_label("match");
        self.line(&format!("{match_label}: {{"));
        self.indented(|emitter| {
            for arm in arms {
                let arm_label = emitter.fresh_label("arm");
                emitter.line(&format!("{arm_label}: {{"));
                emitter.indented(|emitter| {
                    emitter.statements(&arm.statements, Some(&arm_label));
                    let result = emitter.atom(&arm.result);
                    emitter.line(&format!("{target} = {result};"));
                    emitter.line(&format!("break {match_label};"));
                });
                emitter.line("}");
            }
            emitter.line("runtime.unreachable();");
        });
        self.line("}");
    }

    fn fresh_label(&mut self, kind: &str) -> String {
        let label = format!("${kind}{}", self.next_label);
        self.next_label += 1;
        label
    }

    fn simple_value(&self, value: &Value) -> String {
        match value {
            Value::Atom(atom) => self.atom(atom),
            Value::Field { record, field } => format!("{}.{field}", self.atom(record)),
            Value::Construct { tag, fields } => self.construct(tag.as_deref(), fields),
            Value::HasTag { value, tag } => {
                format!("{}.$tag === {}", self.atom(value), text_literal(tag))
            }
            Value::Binary {
                operator,
                left,
                right,
            } => self.binary(*operator, left, right),
            Value::Interpolate { parts } => self.interpolation(parts),
            Value::Call {
                function,
                evidence,
                arguments,
            } => {
                let mut call_arguments = vec![evidence_name(*evidence)];
                call_arguments.extend(self.atoms(arguments));
                format!("$function_{function}({})", call_arguments.join(", "))
            }
            Value::Perform {
                evidence,
                effect,
                operation,
                arguments,
            } => format!(
                "{}[{}].{operation}({})",
                evidence_name(*evidence),
                text_literal(effect),
                self.atoms(arguments).join(", ")
            ),
            Value::Abort { value } => format!("runtime.abort($abort, {})", self.atom(value)),
            Value::Provide { .. } | Value::Match { .. } => {
                unreachable!("provide and match are emitted as statements")
            }
        }
    }

    fn construct(&self, tag: Option<&str>, fields: &[(String, Atom)]) -> String {
        let mut entries = Vec::new();
        if let Some(tag) = tag {
            entries.push(format!("$tag: {}", text_literal(tag)));
        }
        entries.extend(
            fields
                .iter()
                .map(|(name, atom)| format!("{name}: {}", self.atom(atom))),
        );
        format!("{{ {} }}", entries.join(", "))
    }

    fn binary(&self, operator: BinaryOperator, left: &Atom, right: &Atom) -> String {
        let left = self.atom(left);
        let right = self.atom(right);
        let infix = |symbol: &str| format!("{left} {symbol} {right}");
        match operator {
            BinaryOperator::Add => infix("+"),
            BinaryOperator::Subtract => infix("-"),
            BinaryOperator::Multiply => infix("*"),
            BinaryOperator::Less => infix("<"),
            BinaryOperator::LessEqual => infix("<="),
            BinaryOperator::Greater => infix(">"),
            BinaryOperator::GreaterEqual => infix(">="),
            BinaryOperator::Divide => format!("runtime.divide({left}, {right})"),
            BinaryOperator::Remainder => format!("runtime.remainder({left}, {right})"),
            BinaryOperator::Equal => format!("runtime.equals({left}, {right})"),
        }
    }

    fn interpolation(&self, parts: &[InterpolationPart]) -> String {
        if parts.is_empty() {
            return text_literal("");
        }
        parts
            .iter()
            .map(|part| match part {
                InterpolationPart::Literal(text) => text_literal(text),
                InterpolationPart::Text(atom) => self.atom(atom),
                InterpolationPart::Integer(atom) | InterpolationPart::Boolean(atom) => {
                    format!("String({})", self.atom(atom))
                }
            })
            .collect::<Vec<_>>()
            .join(" + ")
    }

    fn atoms(&self, atoms: &[Atom]) -> Vec<String> {
        atoms.iter().map(|atom| self.atom(atom)).collect()
    }

    fn atom(&self, atom: &Atom) -> String {
        match atom {
            Atom::Local(id) => self.names.get(*id).to_string(),
            Atom::Integer(value) if *value < 0 => format!("({value})"),
            Atom::Integer(value) => value.to_string(),
            Atom::Text(text) => text_literal(text),
            Atom::Boolean(value) => value.to_string(),
            Atom::Unit => "undefined".to_string(),
        }
    }
}
