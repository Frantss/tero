use std::collections::{BTreeSet, HashMap};

use crate::core::ir::{
    Atom, BinaryOperator, Block, Callee, Comparator, Comparison, Element, Function, Handler,
    HandlerApplication, HandlerReference, InterpolationPart, Key, KeyPart, Lambda, Local, LocalId,
    Machine, MapPart, Numeric, Ordering, Printer, Program, Statement, UnaryOperator, Value,
    Witness,
};

use super::literal::{int_literal, template_literal, text_literal};
use super::names::{LocalNames, function_name, handler_name, machine_name, native_identifier};
use super::runtime_source;

const ERROR_VARIABLE: &str = "$error";
const RESTART_LABEL: &str = "$restart";
const LOOP_PREFIX: &str = "$loop_";

pub struct Emitter<'a> {
    program: &'a Program,
    names: LocalNames,
    output: String,
    depth: usize,
    next_temporary: u32,
    helpers: BTreeSet<&'static str>,
    decimals: Vec<(String, i64)>,
    decimal_names: HashMap<(String, i64), String>,
    tags: Vec<u32>,
    witnesses: Vec<String>,
    witness_names: HashMap<String, String>,
    natives: BTreeSet<String>,
    current_parameters: Vec<LocalId>,
}

pub fn render(program: &Program) -> String {
    let mut emitter = Emitter {
        program,
        names: LocalNames::collect(program),
        output: String::new(),
        depth: 0,
        next_temporary: 0,
        helpers: BTreeSet::new(),
        decimals: Vec::new(),
        decimal_names: HashMap::new(),
        tags: Vec::new(),
        witnesses: Vec::new(),
        witness_names: HashMap::new(),
        natives: BTreeSet::new(),
        current_parameters: Vec::new(),
    };
    emitter.helper("run");
    emitter.definitions();
    emitter.finish()
}

impl Emitter<'_> {
    fn definitions(&mut self) {
        let program = self.program;
        for function in &program.functions {
            self.function(function);
            self.output.push('\n');
        }
        for handler in &program.handlers {
            self.handler(handler);
            self.output.push('\n');
        }
        for machine in &program.machines {
            self.machine(machine);
            self.output.push('\n');
        }
    }

    fn finish(self) -> String {
        let mut source = String::new();
        source.push_str("\"use strict\";\n");
        source.push_str(&runtime_source());
        let helpers: Vec<&str> = self.helpers.iter().copied().collect();
        source.push_str(&format!("const {{ {} }} = runtime;\n", helpers.join(", ")));
        for native in &self.natives {
            source.push_str(&format!(
                "const $native_{native} = runtime.natives.{native};\n"
            ));
        }
        for (coefficient, exponent) in &self.decimals {
            source.push_str(&format!(
                "const {} = runtime.decimal({coefficient}n, {exponent});\n",
                self.decimal_name(coefficient, *exponent)
            ));
        }
        for tag in &self.tags {
            source.push_str(&format!("const $tag_{tag} = {{ $tag: {tag} }};\n"));
        }
        for (index, witness) in self.witnesses.iter().enumerate() {
            source.push_str(&format!("const $witness_{index} = {witness};\n"));
        }
        source.push_str(&self.output);
        let entry = &self.program.functions[self.program.entry.0 as usize];
        source.push_str(&format!(
            "run({}, {});\n",
            function_name(entry),
            entry.waits
        ));
        source
    }

    fn helper(&mut self, name: &'static str) -> &'static str {
        self.helpers.insert(name);
        name
    }

    fn local(&self, id: LocalId) -> String {
        self.names.get(id)
    }

    fn temporary(&mut self, prefix: &str) -> String {
        let index = self.next_temporary;
        self.next_temporary += 1;
        format!("${prefix}_{index}")
    }

    fn line(&mut self, text: &str) {
        for _ in 0..self.depth {
            self.output.push_str("  ");
        }
        self.output.push_str(text);
        self.output.push('\n');
    }

    fn open_line(&mut self, text: &str) {
        for _ in 0..self.depth {
            self.output.push_str("  ");
        }
        self.output.push_str(text);
        self.output.push('\n');
    }

    fn indented(&mut self, body: impl FnOnce(&mut Self)) {
        self.depth += 1;
        body(self);
        self.depth -= 1;
    }

    fn function(&mut self, function: &Function) {
        self.current_parameters = function
            .parameters
            .iter()
            .map(|parameter| parameter.id)
            .collect();
        let keyword = if function.waits {
            "function*"
        } else {
            "function"
        };
        let parameters = self.signature_parameters(
            function.evidence.as_ref(),
            &function.witnesses,
            &function.parameters,
        );
        self.line(&format!(
            "{keyword} {}({}) {{",
            function_name(function),
            parameters.join(", ")
        ));
        self.indented(|emitter| {
            if function.loops {
                let parameters: Vec<String> = function
                    .parameters
                    .iter()
                    .map(|parameter| emitter.local(parameter.id))
                    .collect();
                for parameter in &parameters {
                    emitter.line(&format!("let {LOOP_PREFIX}{parameter} = {parameter};"));
                }
                emitter.line(&format!("{RESTART_LABEL}: while (true) {{"));
                emitter.indented(|emitter| {
                    for parameter in &parameters {
                        emitter.line(&format!("const {parameter} = {LOOP_PREFIX}{parameter};"));
                    }
                    emitter.returning_block(&function.body);
                    if matches!(function.body.result, Atom::Unit) {
                        emitter.line("return;");
                    }
                });
                emitter.line("}");
            } else {
                emitter.returning_block(&function.body);
            }
        });
        self.line("}");
    }

    fn handler(&mut self, handler: &Handler) {
        let mut parameters = self.signature_parameters(
            Some(&handler.evidence),
            &handler.witnesses,
            &handler.parameters,
        );
        let marker = match &handler.marker {
            Some(marker) => self.local(marker.id),
            None => format!("$abort_marker_{}", handler.id.0),
        };
        parameters.insert(1, marker);
        self.line(&format!(
            "function* {}({}) {{",
            handler_name(handler),
            parameters.join(", ")
        ));
        self.indented(|emitter| {
            emitter.current_parameters = Vec::new();
            emitter.statements(&handler.setup, None);
            emitter.line("return {");
            emitter.indented(|emitter| {
                for operation in &handler.operations {
                    emitter.operation(operation);
                }
                if let Some(finally) = &handler.finally {
                    emitter.line("*$finally(completed) {");
                    emitter.indented(|emitter| emitter.returning_block(finally));
                    emitter.line("},");
                }
            });
            emitter.line("};");
        });
        self.line("}");
    }

    fn operation(&mut self, operation: &crate::core::ir::Operation) {
        let parameters: Vec<String> = operation
            .parameters
            .iter()
            .map(|parameter| self.local(parameter.id))
            .collect();
        self.line(&format!(
            "*{}({}) {{",
            operation.name,
            parameters.join(", ")
        ));
        self.indented(|emitter| emitter.returning_block(&operation.body));
        self.line("},");
    }

    fn machine(&mut self, machine: &Machine) {
        let parameters = self.signature_parameters(
            Some(&machine.evidence),
            &machine.witnesses,
            &machine.parameters,
        );
        self.line(&format!(
            "function* {}({}) {{",
            machine_name(machine),
            parameters.join(", ")
        ));
        self.indented(|emitter| {
            emitter.line("return yield* machine(");
            emitter.indented(|emitter| {
                let evidence = emitter.local(machine.evidence.id);
                emitter.line(&format!("{evidence},"));
                emitter.line(&format!("function* ({evidence}) {{"));
                emitter.indented(|emitter| {
                    emitter.current_parameters = Vec::new();
                    emitter.returning_block(&machine.initial);
                });
                emitter.line("},");
                emitter.line(&format!(
                    "function* ({evidence}, {}, {}) {{",
                    emitter.local(machine.state.id),
                    emitter.local(machine.event.id)
                ));
                emitter.indented(|emitter| {
                    emitter.current_parameters = Vec::new();
                    emitter.returning_block(&machine.transition);
                });
                emitter.line("},");
            });
            emitter.line(");");
        });
        self.line("}");
        self.helper("machine");
    }

    fn signature_parameters(
        &self,
        evidence: Option<&Local>,
        witnesses: &[Local],
        parameters: &[Local],
    ) -> Vec<String> {
        let mut names = Vec::new();
        if let Some(evidence) = evidence {
            names.push(self.local(evidence.id));
        }
        for witness in witnesses {
            names.push(self.local(witness.id));
        }
        for parameter in parameters {
            names.push(self.local(parameter.id));
        }
        names
    }

    fn returning_block(&mut self, block: &Block) {
        self.statements(&block.statements, None);
        if !matches!(block.result, Atom::Unit) {
            let result = self.atom(&block.result);
            self.line(&format!("return {result};"));
        }
    }

    fn block_content(&mut self, target: Option<&str>, block: &Block, check_label: Option<&str>) {
        self.statements(&block.statements, check_label);
        let restarts = matches!(
            block.statements.last(),
            Some(
                Statement::Let {
                    value: Value::Restart { .. },
                    ..
                } | Statement::Run {
                    value: Value::Restart { .. }
                }
            )
        );
        if let Some(target) = target
            && !restarts
        {
            let result = self.atom(&block.result);
            self.line(&format!("{target} = {result};"));
        }
    }

    fn statements(&mut self, statements: &[Statement], check_label: Option<&str>) {
        for statement in statements {
            match statement {
                Statement::Let { local, value } => self.binding(local, value),
                Statement::Run { value } => self.discard(value),
                Statement::Check { condition } => {
                    let label = check_label.expect("a check belongs to a match arm");
                    let condition = self.atom(condition);
                    self.line(&format!("if (!{condition}) break {label};"));
                }
            }
        }
    }

    fn binding(&mut self, local: &Local, value: &Value) {
        let name = self.local(local.id);
        match value {
            Value::Match { arms } => {
                self.line(&format!("let {name};"));
                self.match_block(Some(&name), arms);
            }
            Value::Provide {
                evidence,
                handler,
                inner_evidence,
                available,
                body,
            } => self.provide(
                Some(&name),
                *evidence,
                handler,
                inner_evidence,
                available,
                body,
            ),
            Value::Lambda(lambda) => self.bind_lambda(&name, lambda),
            Value::Restart { arguments } => self.restart(arguments),
            Value::And { left, right } if !right.statements.is_empty() => {
                self.conditional(&name, left, right, true);
            }
            Value::Or { left, right } if !right.statements.is_empty() => {
                self.conditional(&name, left, right, false);
            }
            _ => {
                let value = self.value(value);
                self.line(&format!("const {name} = {value};"));
            }
        }
    }

    fn discard(&mut self, value: &Value) {
        match value {
            Value::Match { arms } => self.match_block(None, arms),
            Value::Provide {
                evidence,
                handler,
                inner_evidence,
                available,
                body,
            } => self.provide(None, *evidence, handler, inner_evidence, available, body),
            Value::Restart { arguments } => self.restart(arguments),
            Value::And { left, right } if !right.statements.is_empty() => {
                self.conditional_discard(left, right, true);
            }
            Value::Or { left, right } if !right.statements.is_empty() => {
                self.conditional_discard(left, right, false);
            }
            _ => {
                let value = self.value(value);
                self.line(&format!("{value};"));
            }
        }
    }

    fn conditional(&mut self, target: &str, left: &Atom, right: &Block, is_and: bool) {
        let left = self.atom(left);
        if right.statements.is_empty() {
            let right = self.atom(&right.result);
            let operator = if is_and { "&&" } else { "||" };
            self.line(&format!("const {target} = {left} {operator} {right};"));
            return;
        }
        let negation = if is_and { "" } else { "!" };
        self.line(&format!("let {target} = {left};"));
        self.line(&format!("if ({negation}{target}) {{"));
        self.indented(|emitter| {
            emitter.statements(&right.statements, None);
            let right = emitter.atom(&right.result);
            emitter.line(&format!("{target} = {right};"));
        });
        self.line("}");
    }

    fn conditional_discard(&mut self, left: &Atom, right: &Block, is_and: bool) {
        let left = self.atom(left);
        if right.statements.is_empty() {
            let right = self.atom(&right.result);
            let operator = if is_and { "&&" } else { "||" };
            self.line(&format!("{left} {operator} {right};"));
            return;
        }
        let negation = if is_and { "" } else { "!" };
        self.line(&format!("if ({negation}{left}) {{"));
        self.indented(|emitter| emitter.statements(&right.statements, None));
        self.line("}");
    }

    fn match_block(&mut self, target: Option<&str>, arms: &[Block]) {
        let match_label = self.temporary("match");
        self.line(&format!("{match_label}: {{"));
        self.indented(|emitter| {
            let last = arms.len() - 1;
            for (index, arm) in arms.iter().enumerate() {
                if index == last {
                    emitter.line("{");
                    emitter.indented(|emitter| {
                        emitter.block_content(target, arm, Some(&match_label));
                    });
                    emitter.line("}");
                } else {
                    let arm_label = emitter.temporary("arm");
                    emitter.line(&format!("{arm_label}: {{"));
                    emitter.indented(|emitter| {
                        emitter.block_content(target, arm, Some(&arm_label));
                        emitter.line(&format!("break {match_label};"));
                    });
                    emitter.line("}");
                }
            }
        });
        self.line("}");
    }

    fn bind_lambda(&mut self, target: &str, lambda: &Lambda) {
        let head = self.lambda_head(lambda);
        if lambda.body.statements.is_empty() {
            let result = self.atom(&lambda.body.result);
            if lambda.waits {
                self.line(&format!("const {target} = {head} {{ return {result}; }};"));
            } else {
                self.line(&format!("const {target} = {head} {result};"));
            }
            return;
        }
        self.open_line(&format!("const {target} = {head} {{"));
        self.depth += 1;
        self.statements(&lambda.body.statements, None);
        if !matches!(lambda.body.result, Atom::Unit) {
            let result = self.atom(&lambda.body.result);
            self.line(&format!("return {result};"));
        }
        self.depth -= 1;
        self.line("};");
    }

    fn lambda_head(&self, lambda: &Lambda) -> String {
        let mut parameters = Vec::new();
        if let Some(evidence) = &lambda.evidence {
            parameters.push(self.local(evidence.id));
        }
        for parameter in &lambda.parameters {
            parameters.push(self.local(parameter.id));
        }
        let parameters = parameters.join(", ");
        if lambda.waits {
            format!("function* ({parameters})")
        } else {
            format!("({parameters}) =>")
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn provide(
        &mut self,
        target: Option<&str>,
        evidence: Option<LocalId>,
        application: &HandlerApplication,
        inner_evidence: &Local,
        available: &Option<Vec<Key>>,
        body: &Block,
    ) {
        let outer = evidence
            .map(|id| self.local(id))
            .unwrap_or_else(|| "undefined".to_string());
        let marker = if application.aborts {
            let marker = self.temporary("marker");
            self.helper("marker");
            self.line(&format!("const {marker} = marker();"));
            Some(marker)
        } else {
            None
        };
        let factory = self.factory_name(application);
        let handler = self.temporary("handler");
        let mut arguments = vec![outer.clone()];
        if matches!(application.handler, HandlerReference::Declared(_)) {
            arguments.push(marker.clone().unwrap_or_else(|| "undefined".to_string()));
        }
        for witness in &application.witnesses {
            arguments.push(self.witness_value(witness));
        }
        for argument in &application.arguments {
            arguments.push(self.atom(argument));
        }
        self.line(&format!(
            "const {handler} = yield* {factory}({});",
            arguments.join(", ")
        ));
        let inner = self.local(inner_evidence.id);
        match available {
            None => {
                self.helper("extend");
                let key = self.key_expression(&application.key);
                self.line(&format!(
                    "const {inner} = extend({outer}, {key}, {handler});"
                ));
            }
            Some(keys) => {
                let mut entries = Vec::new();
                for key in keys {
                    let expression = self.key_expression(key);
                    entries.push(format!(
                        "{}: {outer}[{expression}]",
                        self.key_property(key, &expression)
                    ));
                }
                let expression = self.key_expression(&application.key);
                entries.push(format!(
                    "{}: {handler}",
                    self.key_property(&application.key, &expression)
                ));
                self.line(&format!("const {inner} = {{ {} }};", entries.join(", ")));
            }
        }
        let closes =
            application.has_finally || matches!(application.handler, HandlerReference::Native(_));
        if !application.aborts && !closes {
            if let Some(target) = target {
                self.statements(&body.statements, None);
                let result = self.atom(&body.result);
                self.line(&format!("const {target} = {result};"));
            } else {
                self.statements(&body.statements, None);
            }
            return;
        }
        if let Some(target) = target {
            self.line(&format!("let {target};"));
        }
        let completed = if closes {
            Some(self.temporary("completed"))
        } else {
            None
        };
        if let Some(completed) = &completed {
            self.line(&format!("let {completed} = false;"));
        }
        self.line("try {");
        self.indented(|emitter| {
            emitter.statements(&body.statements, None);
            if let Some(target) = target {
                let result = emitter.atom(&body.result);
                emitter.line(&format!("{target} = {result};"));
            }
            if let Some(completed) = &completed {
                emitter.line(&format!("{completed} = true;"));
            }
        });
        if application.aborts {
            self.helper("caught");
            let marker = marker.expect("an aborting handler has a marker");
            self.line(&format!("}} catch ({ERROR_VARIABLE}) {{"));
            self.indented(|emitter| match target {
                Some(target) => {
                    emitter.line(&format!("{target} = caught({ERROR_VARIABLE}, {marker});"));
                }
                None => {
                    emitter.line(&format!("caught({ERROR_VARIABLE}, {marker});"));
                }
            });
            if completed.is_some() {
                self.line("} finally {");
            } else {
                self.line("}");
            }
        } else {
            self.line("} finally {");
        }
        if let Some(completed) = &completed {
            self.helper("close");
            self.indented(|emitter| {
                emitter.line(&format!("yield* close({handler}, {completed});"));
            });
            self.line("}");
        }
    }

    fn factory_name(&self, application: &HandlerApplication) -> String {
        match &application.handler {
            HandlerReference::Declared(id) => handler_name(&self.program.handlers[id.0 as usize]),
            HandlerReference::Native(name) => format!("runtime.handlers.{name}"),
            HandlerReference::Machine(id) => machine_name(&self.program.machines[id.0 as usize]),
        }
    }

    fn restart(&mut self, arguments: &[Atom]) {
        if !self.current_parameters.is_empty() {
            let parameters = self.current_parameters.clone();
            let mut text = String::new();
            for (index, argument) in arguments.iter().enumerate() {
                let value = self.atom(argument);
                let parameter = self.local(parameters[index]);
                text.push_str(&format!("{LOOP_PREFIX}{parameter} = {value}; "));
            }
            self.line(text.trim_end());
        }
        self.line(&format!("continue {RESTART_LABEL};"));
    }

    fn value(&mut self, value: &Value) -> String {
        match value {
            Value::Atom(atom) => self.atom(atom),
            Value::Field { record, field } => format!("{}.{field}", self.atom(record)),
            Value::Record { fields } => {
                let entries: Vec<String> = fields
                    .iter()
                    .map(|(field, atom)| format!("{field}: {}", self.atom(atom)))
                    .collect();
                if entries.is_empty() {
                    return "{}".to_string();
                }
                format!("{{ {} }}", entries.join(", "))
            }
            Value::Variant { tag, fields } => {
                if fields.is_empty() {
                    return self.tag_constant(*tag);
                }
                let mut entries = vec![format!("$tag: {tag}")];
                for (field, atom) in fields {
                    entries.push(format!("{field}: {}", self.atom(atom)));
                }
                format!("{{ {} }}", entries.join(", "))
            }
            Value::Array { elements } => {
                let parts: Vec<String> = elements
                    .iter()
                    .map(|element| match element {
                        Element::Item(atom) => self.atom(atom),
                        Element::Spread(atom) => format!("...{}", self.atom(atom)),
                    })
                    .collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Map { parts } => {
                let mut expression: Option<String> = None;
                for part in parts {
                    expression = Some(match part {
                        MapPart::Entry(key, value) => {
                            let helper = self.helper("mapInsert");
                            let base = self.collection_base(expression.take(), "mapEmpty");
                            let key = self.atom(key);
                            let value = self.atom(value);
                            format!("{helper}({base}, {key}, {value})")
                        }
                        MapPart::Spread(atom) => {
                            let atom = self.atom(atom);
                            match expression.take() {
                                Some(base) => {
                                    let helper = self.helper("mapMerge");
                                    format!("{helper}({base}, {atom})")
                                }
                                None => atom,
                            }
                        }
                    });
                }
                expression.unwrap_or_else(|| self.helper("mapEmpty").to_string())
            }
            Value::Set { elements } => {
                let mut expression: Option<String> = None;
                for element in elements {
                    expression = Some(match element {
                        Element::Item(atom) => {
                            let helper = self.helper("setInsert");
                            let base = self.collection_base(expression.take(), "setEmpty");
                            let atom = self.atom(atom);
                            format!("{helper}({base}, {atom})")
                        }
                        Element::Spread(atom) => {
                            let atom = self.atom(atom);
                            match expression.take() {
                                Some(base) => {
                                    let helper = self.helper("setMerge");
                                    format!("{helper}({base}, {atom})")
                                }
                                None => atom,
                            }
                        }
                    });
                }
                expression.unwrap_or_else(|| self.helper("setEmpty").to_string())
            }
            Value::ArrayLength { array } => format!("{}.length", self.atom(array)),
            Value::ArrayElement { array, index } => format!("{}[{index}]", self.atom(array)),
            Value::ArrayRest { array, from } => format!("{}.slice({from})", self.atom(array)),
            Value::HasTag { value, tag } => format!("{}.$tag === {tag}", self.atom(value)),
            Value::Unary { operator, operand } => self.unary(*operator, operand),
            Value::Binary {
                operator,
                left,
                right,
            } => self.binary(*operator, left, right),
            Value::And { left, right } => {
                let left = self.atom(left);
                let right = self.atom(&right.result);
                format!("{left} && {right}")
            }
            Value::Or { left, right } => {
                let left = self.atom(left);
                let right = self.atom(&right.result);
                format!("{left} || {right}")
            }
            Value::Interpolate { parts } => self.interpolate(parts),
            Value::Call {
                callee,
                evidence,
                witnesses,
                arguments,
            } => self.call(callee, *evidence, witnesses, arguments),
            Value::Perform {
                evidence,
                key,
                operation,
                passes_evidence,
                witnesses,
                arguments,
            } => {
                let evidence = self.local(*evidence);
                let key = self.key_expression(key);
                let mut values = Vec::new();
                if *passes_evidence {
                    values.push(evidence.clone());
                }
                for witness in witnesses {
                    values.push(self.witness_value(witness));
                }
                for argument in arguments {
                    values.push(self.atom(argument));
                }
                format!(
                    "yield* {evidence}[{key}].{operation}({})",
                    values.join(", ")
                )
            }
            Value::Abort { marker, value } => {
                self.helper("abort");
                let marker = self.local(*marker);
                let value = self.atom(value);
                format!("abort({marker}, {value})")
            }
            Value::Match { .. } => panic!("a match is emitted as a labeled block"),
            Value::Provide { .. } => panic!("a with block is emitted as statements"),
            Value::Lambda(lambda) => {
                if !lambda.body.statements.is_empty() {
                    panic!("a lambda with statements is emitted as a binding");
                }
                let head = self.lambda_head(lambda);
                let result = self.atom(&lambda.body.result);
                if lambda.waits {
                    format!("{head} {{ return {result}; }}")
                } else {
                    format!("{head} {result}")
                }
            }
            Value::Then { state, action } => {
                self.helper("then");
                let state = self.atom(state);
                let action = self.atom(action);
                format!("then({state}, {action})")
            }
            Value::Restart { .. } => panic!("a restart is emitted as statements"),
        }
    }

    fn atom(&mut self, atom: &Atom) -> String {
        match atom {
            Atom::Local(id) => self.local(*id),
            Atom::Int(text) => int_literal(text),
            Atom::Float(text) => text.clone(),
            Atom::Decimal {
                coefficient,
                exponent,
            } => self.decimal_constant(coefficient, *exponent),
            Atom::String(text) => text_literal(text),
            Atom::Bool(value) => value.to_string(),
            Atom::Unit => "undefined".to_string(),
            Atom::Function(id) => function_name(&self.program.functions[id.0 as usize]),
        }
    }

    fn decimal_constant(&mut self, coefficient: &str, exponent: i64) -> String {
        let key = (coefficient.to_string(), exponent);
        if let Some(name) = self.decimal_names.get(&key) {
            return name.clone();
        }
        let name = format!("$decimal_{}", self.decimals.len());
        self.decimals.push(key.clone());
        self.decimal_names.insert(key, name.clone());
        name
    }

    fn decimal_name(&self, coefficient: &str, exponent: i64) -> String {
        self.decimal_names
            .get(&(coefficient.to_string(), exponent))
            .expect("a hoisted decimal has a name")
            .clone()
    }

    fn tag_constant(&mut self, tag: u32) -> String {
        if !self.tags.contains(&tag) {
            self.tags.push(tag);
        }
        format!("$tag_{tag}")
    }

    fn unary(&mut self, operator: UnaryOperator, operand: &Atom) -> String {
        match operator {
            UnaryOperator::IntNegate => {
                let helper = self.helper("intNegate");
                format!("{helper}({})", self.atom(operand))
            }
            UnaryOperator::FloatNegate => {
                let operand = self.atom(operand);
                if operand.starts_with('-') {
                    format!("-({operand})")
                } else {
                    format!("-{operand}")
                }
            }
            UnaryOperator::DecimalNegate => {
                let helper = self.helper("decimalNegate");
                format!("{helper}({})", self.atom(operand))
            }
            UnaryOperator::Not => format!("!{}", self.atom(operand)),
        }
    }

    fn binary(&mut self, operator: BinaryOperator, left: &Atom, right: &Atom) -> String {
        match operator {
            BinaryOperator::IntAdd
            | BinaryOperator::IntSubtract
            | BinaryOperator::IntMultiply
            | BinaryOperator::IntDivide => {
                let helper = self.helper(int_helper(operator));
                format!("{helper}({}, {})", self.atom(left), self.atom(right))
            }
            BinaryOperator::FloatAdd
            | BinaryOperator::FloatSubtract
            | BinaryOperator::FloatMultiply
            | BinaryOperator::FloatDivide => {
                let symbol = float_symbol(operator);
                format!("{} {symbol} {}", self.atom(left), self.atom(right))
            }
            BinaryOperator::DecimalAdd
            | BinaryOperator::DecimalSubtract
            | BinaryOperator::DecimalMultiply
            | BinaryOperator::DecimalDivide => {
                let helper = self.helper(decimal_helper(operator));
                format!("{helper}({}, {})", self.atom(left), self.atom(right))
            }
            BinaryOperator::Compare(comparison, ordering) => {
                let left = self.atom(left);
                let right = self.atom(right);
                match comparison {
                    Comparison::Primitive => {
                        format!("{left} {} {right}", ordering_symbol(ordering))
                    }
                    Comparison::Decimal => {
                        let helper = self.helper("decimalCompare");
                        format!("{helper}({left}, {right}) {} 0", ordering_symbol(ordering))
                    }
                }
            }
            BinaryOperator::Equal(equality) => self.equality(equality, left, right, false),
            BinaryOperator::NotEqual(equality) => self.equality(equality, left, right, true),
        }
    }

    fn equality(
        &mut self,
        equality: crate::core::ir::Equality,
        left: &Atom,
        right: &Atom,
        negated: bool,
    ) -> String {
        use crate::core::ir::Equality;
        let left = self.atom(left);
        let right = self.atom(right);
        let positive = match equality {
            Equality::Primitive => format!("{left} === {right}"),
            Equality::Decimal => {
                let helper = self.helper("decimalEquals");
                format!("{helper}({left}, {right})")
            }
            Equality::Tag => format!("{left}.$tag === {right}.$tag"),
            Equality::Structural => {
                let helper = self.helper("equals");
                format!("{helper}({left}, {right})")
            }
        };
        if negated {
            match equality {
                Equality::Primitive => format!("{left} !== {right}"),
                Equality::Tag => format!("{left}.$tag !== {right}.$tag"),
                _ => format!("!{positive}"),
            }
        } else {
            positive
        }
    }

    fn interpolate(&mut self, parts: &[InterpolationPart]) -> String {
        let mut text = String::from("`");
        for part in parts {
            match part {
                InterpolationPart::Literal(literal) => text.push_str(&template_literal(literal)),
                InterpolationPart::Value { value, printer } => {
                    let value = self.atom(value);
                    match printer {
                        Printer::String | Printer::Int | Printer::Bool => {
                            text.push_str(&format!("${{{value}}}"));
                        }
                        Printer::Unit => text.push_str("()"),
                        Printer::Float => {
                            let helper = self.helper("printFloat");
                            text.push_str(&format!("${{{helper}({value})}}"));
                        }
                        Printer::Decimal => {
                            let helper = self.helper("printDecimal");
                            text.push_str(&format!("${{{helper}({value})}}"));
                        }
                        Printer::Function(id) => {
                            let function = function_name(&self.program.functions[id.0 as usize]);
                            text.push_str(&format!("${{{function}({value})}}"));
                        }
                        Printer::Local(id) => {
                            let function = self.local(*id);
                            text.push_str(&format!("${{{function}({value})}}"));
                        }
                    }
                }
            }
        }
        text.push('`');
        text
    }

    fn call(
        &mut self,
        callee: &Callee,
        evidence: Option<LocalId>,
        witnesses: &[Witness],
        arguments: &[Atom],
    ) -> String {
        let evidence = evidence.map(|id| self.local(id));
        match callee {
            Callee::Function(id) => {
                let function = &self.program.functions[id.0 as usize];
                let name = function_name(function);
                let waits = function.waits;
                let mut values: Vec<String> = witnesses
                    .iter()
                    .map(|witness| self.witness_value(witness))
                    .collect();
                values.extend(arguments.iter().map(|argument| self.atom(argument)));
                self.callable(name, waits, evidence, values)
            }
            Callee::Native {
                name,
                waits: native_waits,
            } => {
                let identifier = native_identifier(name, *native_waits);
                self.natives.insert(identifier.clone());
                let variable = format!("$native_{identifier}");
                let mut values: Vec<String> = witnesses
                    .iter()
                    .map(|witness| self.witness_value(witness))
                    .collect();
                values.extend(arguments.iter().map(|argument| self.atom(argument)));
                self.callable(variable, *native_waits, evidence, values)
            }
            Callee::Value(atom) => {
                let callable = self.atom(atom);
                let values: Vec<String> = arguments
                    .iter()
                    .map(|argument| self.atom(argument))
                    .collect();
                if let Some(evidence) = evidence {
                    let is_waiting = self.helper("isWaiting");
                    let mut waiting = vec![evidence];
                    waiting.extend(values.iter().cloned());
                    format!(
                        "({is_waiting}({callable}) ? yield* {callable}({}) : {callable}({}))",
                        waiting.join(", "),
                        values.join(", ")
                    )
                } else {
                    let call_plain = self.helper("callPlain");
                    let mut all = vec![callable];
                    all.extend(values);
                    format!("{call_plain}({})", all.join(", "))
                }
            }
        }
    }

    fn callable(
        &mut self,
        name: String,
        waits: bool,
        evidence: Option<String>,
        values: Vec<String>,
    ) -> String {
        if !waits {
            return format!("{name}({})", values.join(", "));
        }
        match evidence {
            Some(evidence) => {
                let mut all = vec![evidence];
                all.extend(values);
                format!("yield* {name}({})", all.join(", "))
            }
            None => {
                let complete = self.helper("complete");
                let mut all = vec!["undefined".to_string()];
                all.extend(values);
                format!("{complete}({name}({}))", all.join(", "))
            }
        }
    }

    fn witness_value(&mut self, witness: &Witness) -> String {
        match witness {
            Witness::TypeName(key) => self.key_expression(key),
            Witness::Printer(printer) => {
                let (expression, closed) = self.printer_expression(printer);
                self.closed_witness(expression, closed)
            }
            Witness::Comparator(comparator) => {
                let (expression, closed) = self.comparator_expression(comparator);
                self.closed_witness(expression, closed)
            }
            Witness::Number(numeric) => {
                let (expression, closed) = self.numeric_expression(numeric);
                self.closed_witness(expression, closed)
            }
        }
    }

    fn closed_witness(&mut self, expression: String, closed: bool) -> String {
        if !closed {
            return expression;
        }
        if let Some(name) = self.witness_names.get(&expression) {
            return name.clone();
        }
        let name = format!("$witness_{}", self.witnesses.len());
        self.witnesses.push(expression.clone());
        self.witness_names.insert(expression, name.clone());
        name
    }

    fn printer_expression(&mut self, printer: &Printer) -> (String, bool) {
        let helper = match printer {
            Printer::Int => self.helper("printInt"),
            Printer::Float => self.helper("printFloat"),
            Printer::Decimal => self.helper("printDecimal"),
            Printer::String => self.helper("printString"),
            Printer::Bool => self.helper("printBool"),
            Printer::Unit => self.helper("printUnit"),
            Printer::Function(id) => {
                return (function_name(&self.program.functions[id.0 as usize]), true);
            }
            Printer::Local(id) => return (self.local(*id), false),
        };
        (helper.to_string(), true)
    }

    fn comparator_expression(&mut self, comparator: &Comparator) -> (String, bool) {
        match comparator {
            Comparator::Int => (self.helper("compareInt").to_string(), true),
            Comparator::Float => (self.helper("compareFloat").to_string(), true),
            Comparator::Decimal => (self.helper("compareDecimal").to_string(), true),
            Comparator::String => (self.helper("compareString").to_string(), true),
            Comparator::Descending(inner) => {
                let helper = self.helper("compareDescending");
                let (inner, closed) = self.comparator_expression(inner);
                (format!("{helper}({inner})"), closed)
            }
            Comparator::Fields(fields) => {
                let helper = self.helper("compareFields");
                let mut closed = true;
                let names: Vec<String> =
                    fields.iter().map(|(name, _)| text_literal(name)).collect();
                let comparators: Vec<String> = fields
                    .iter()
                    .map(|(_, field)| {
                        let (expression, field_closed) = self.comparator_expression(field);
                        closed = closed && field_closed;
                        expression
                    })
                    .collect();
                (
                    format!(
                        "{helper}([{}], [{}])",
                        names.join(", "),
                        comparators.join(", ")
                    ),
                    closed,
                )
            }
            Comparator::Local(id) => (self.local(*id), false),
        }
    }

    fn numeric_expression(&mut self, numeric: &Numeric) -> (String, bool) {
        match numeric {
            Numeric::Int => (self.helper("numberInt").to_string(), true),
            Numeric::Float => (self.helper("numberFloat").to_string(), true),
            Numeric::Decimal => (self.helper("numberDecimal").to_string(), true),
            Numeric::Local(id) => (self.local(*id), false),
        }
    }

    fn collection_base(&mut self, expression: Option<String>, empty: &'static str) -> String {
        expression.unwrap_or_else(|| self.helper(empty).to_string())
    }

    fn key_expression(&self, key: &Key) -> String {
        let parts: Vec<String> = key
            .parts
            .iter()
            .map(|part| match part {
                KeyPart::Text(text) => text_literal(text),
                KeyPart::TypeName(id) => self.local(*id),
            })
            .collect();
        if parts.is_empty() {
            return "\"\"".to_string();
        }
        parts.join(" + ")
    }

    fn key_property(&self, key: &Key, expression: &str) -> String {
        if let [KeyPart::Text(text)] = key.parts.as_slice() {
            text_literal(text)
        } else {
            format!("[{expression}]")
        }
    }
}

fn int_helper(operator: BinaryOperator) -> &'static str {
    match operator {
        BinaryOperator::IntAdd => "intAdd",
        BinaryOperator::IntSubtract => "intSubtract",
        BinaryOperator::IntMultiply => "intMultiply",
        _ => "intDivide",
    }
}

fn decimal_helper(operator: BinaryOperator) -> &'static str {
    match operator {
        BinaryOperator::DecimalAdd => "decimalAdd",
        BinaryOperator::DecimalSubtract => "decimalSubtract",
        BinaryOperator::DecimalMultiply => "decimalMultiply",
        _ => "decimalDivide",
    }
}

fn float_symbol(operator: BinaryOperator) -> &'static str {
    match operator {
        BinaryOperator::FloatAdd => "+",
        BinaryOperator::FloatSubtract => "-",
        BinaryOperator::FloatMultiply => "*",
        _ => "/",
    }
}

fn ordering_symbol(ordering: Ordering) -> &'static str {
    match ordering {
        Ordering::Less => "<",
        Ordering::LessEqual => "<=",
        Ordering::Greater => ">",
        Ordering::GreaterEqual => ">=",
    }
}
