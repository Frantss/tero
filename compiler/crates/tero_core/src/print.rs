use crate::{
    ArgMode, ArrayIndex, Block, BlockEnd, Call, Callee, CaseTest, Element, EvidenceRef, Expr,
    FailAction, FailExit, FailRoute, Frontier, Function, FunctionKind, GrowOp, HandlerKind,
    Literal, MachineOperation, Operand, Ownership, PrimOp, Program, ScopeKind, Stmt, TemplatePiece,
    TextPart, TimeKind, TypeId, TypeKind,
};

pub fn print_program(program: &Program) -> String {
    let mut printer = Printer {
        program,
        out: String::new(),
        depth: 0,
    };
    printer.program();
    printer.out
}

struct Printer<'a> {
    program: &'a Program,
    out: String,
    depth: usize,
}

impl Printer<'_> {
    fn line(&mut self, text: &str) {
        for _ in 0..self.depth {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn type_name(&self, ty: TypeId) -> String {
        let Some(definition) = self.program.types.get(ty.0 as usize) else {
            return format!("t{}?", ty.0);
        };
        match &definition.kind {
            TypeKind::Array(item) => format!("Array<{}>", self.type_name(*item)),
            TypeKind::Map(key, value) => {
                format!("Map<{}, {}>", self.type_name(*key), self.type_name(*value))
            }
            TypeKind::Set(item) => format!("Set<{}>", self.type_name(*item)),
            TypeKind::Function { params, result } => {
                let params: Vec<String> = params.iter().map(|p| self.type_name(*p)).collect();
                format!("({}) => {}", params.join(", "), self.type_name(*result))
            }
            TypeKind::Union { members } => {
                let members: Vec<String> = members.iter().map(|m| self.type_name(*m)).collect();
                members.join(" | ")
            }
            TypeKind::Address(machine) => format!("Address<m{}>", machine.0),
            TypeKind::Record { .. } | TypeKind::Sum { .. } => {
                let same_name = self
                    .program
                    .types
                    .iter()
                    .filter(|other| {
                        other.name == definition.name
                            && matches!(other.kind, TypeKind::Record { .. } | TypeKind::Sum { .. })
                    })
                    .count();
                if same_name > 1 {
                    format!("{}#{}", definition.name, ty.0)
                } else {
                    definition.name.clone()
                }
            }
            _ => definition.name.clone(),
        }
    }

    fn program(&mut self) {
        self.line("types");
        self.depth += 1;
        for (index, definition) in self.program.types.iter().enumerate() {
            let text = match &definition.kind {
                TypeKind::Record { fields } => {
                    let fields: Vec<String> = fields
                        .iter()
                        .map(|f| format!("{}: {}", f.name, self.type_name(f.ty)))
                        .collect();
                    format!(
                        "record {} {{ {} }}",
                        self.type_name(TypeId(index as u32)),
                        fields.join(", ")
                    )
                }
                TypeKind::Sum { variants } => {
                    let variants: Vec<String> = variants
                        .iter()
                        .map(|v| {
                            if v.fields.is_empty() {
                                v.name.clone()
                            } else {
                                let fields: Vec<String> = v
                                    .fields
                                    .iter()
                                    .map(|f| format!("{}: {}", f.name, self.type_name(f.ty)))
                                    .collect();
                                format!("{} {{ {} }}", v.name, fields.join(", "))
                            }
                        })
                        .collect();
                    format!(
                        "sum {} = {}",
                        self.type_name(TypeId(index as u32)),
                        variants.join(" | ")
                    )
                }
                TypeKind::Time(kind) => format!("time {}", time_kind(*kind)),
                _ => self.type_name(TypeId(index as u32)),
            };
            self.line(&format!("t{index} {text}"));
        }
        self.depth -= 1;
        self.line("capabilities");
        self.depth += 1;
        for (index, capability) in self.program.capabilities.iter().enumerate() {
            let tag = capability
                .tag
                .as_ref()
                .map(|tag| format!("<{tag}>"))
                .unwrap_or_default();
            let host = capability
                .host
                .map(|host| format!(" host {host:?}"))
                .unwrap_or_default();
            self.line(&format!("c{index} {}{tag}{host}", capability.name));
            self.depth += 1;
            for (slot, operation) in capability.operations.iter().enumerate() {
                let params: Vec<String> = operation
                    .params
                    .iter()
                    .map(|p| self.type_name(*p))
                    .collect();
                let type_args: Vec<String> = operation
                    .type_args
                    .iter()
                    .map(|p| self.type_name(*p))
                    .collect();
                let fails: Vec<String> =
                    operation.fails.iter().map(|p| self.type_name(*p)).collect();
                let implicit: Vec<String> = operation
                    .implicit_evidence
                    .iter()
                    .map(|c| format!("c{}", c.0))
                    .collect();
                let mut text = format!(
                    "slot {slot} {}<{}>({}) -> {}",
                    operation.name,
                    type_args.join(", "),
                    params.join(", "),
                    self.type_name(operation.result)
                );
                if !fails.is_empty() {
                    text.push_str(&format!(" fails {}", fails.join(", ")));
                }
                if !implicit.is_empty() {
                    text.push_str(&format!(" implicit [{}]", implicit.join(", ")));
                }
                self.line(&text);
            }
            self.depth -= 1;
        }
        self.depth -= 1;
        self.line("handlers");
        self.depth += 1;
        for (index, handler) in self.program.handlers.iter().enumerate() {
            let kind = match &handler.kind {
                HandlerKind::Defined {
                    setup,
                    environment,
                    operations,
                    cleanup,
                } => {
                    let operations: Vec<String> =
                        operations.iter().map(|f| format!("f{}", f.0)).collect();
                    let cleanup = cleanup
                        .map(|f| format!(" cleanup f{}", f.0))
                        .unwrap_or_default();
                    format!(
                        "defined setup f{} env {} operations [{}]{cleanup}",
                        setup.0,
                        self.type_name(*environment),
                        operations.join(", ")
                    )
                }
                HandlerKind::Host(host) => format!("host {host:?}"),
                HandlerKind::MachineRun(machine) => format!("machine_run m{}", machine.0),
            };
            self.line(&format!(
                "h{index} {} -> c{} {kind}",
                handler.name, handler.capability.0
            ));
        }
        self.depth -= 1;
        if !self.program.constants.is_empty() {
            self.line("constants");
            self.depth += 1;
            for (index, constant) in self.program.constants.iter().enumerate() {
                self.line(&format!(
                    "k{index} {}: {} = {:?}",
                    constant.name,
                    self.type_name(constant.ty),
                    constant.value
                ));
            }
            self.depth -= 1;
        }
        self.line(&format!("entry f{}", self.program.entry.0));
        for test in &self.program.tests {
            self.line(&format!(
                "test {:?} integration={} f{}",
                test.name, test.integration, test.function.0
            ));
        }
        for suite in &self.program.suites {
            let cases: Vec<String> = suite
                .cases
                .iter()
                .map(|case| format!("{:?} f{}", case.name, case.function.0))
                .collect();
            let needs: Vec<String> = suite.needs.iter().map(|c| format!("c{}", c.0)).collect();
            self.line(&format!(
                "suite {} needs [{}] [{}]",
                suite.name,
                needs.join(", "),
                cases.join(", ")
            ));
        }
        for undecided in &self.program.undecided {
            self.line(&format!("undecided {}", undecided.rule.as_str()));
        }
        for (index, function) in self.program.functions.iter().enumerate() {
            self.function(index, function);
        }
    }

    fn function(&mut self, index: usize, function: &Function) {
        let params: Vec<String> = function
            .params
            .iter()
            .map(|p| {
                format!(
                    "l{}: {}",
                    p.0,
                    self.type_name(function.locals[p.0 as usize].ty)
                )
            })
            .collect();
        self.line(&format!(
            "fn f{index} {}({}) -> {}",
            function.name,
            params.join(", "),
            self.type_name(function.result)
        ));
        self.depth += 1;
        let fails: Vec<String> = function.fails.iter().map(|f| self.type_name(*f)).collect();
        let evidence: Vec<String> = function
            .evidence
            .iter()
            .map(|c| format!("c{}", c.0))
            .collect();
        let captures: Vec<String> = function
            .captures
            .iter()
            .map(|c| format!("l{}", c.0))
            .collect();
        let group = function
            .tail_group
            .map(|g| g.to_string())
            .unwrap_or_else(|| "-".to_string());
        let type_args: Vec<String> = function
            .instance
            .type_args
            .iter()
            .map(|t| self.type_name(*t))
            .collect();
        let bits: Vec<&str> = function
            .instance
            .callback_suspends
            .iter()
            .map(|bit| if *bit { "wait" } else { "direct" })
            .collect();
        self.line(&format!(
            "kind {}; suspends {}; tail_group {group}",
            kind_text(function.kind),
            function.suspends
        ));
        self.line(&format!(
            "instance {} <{}> [{}]",
            function.instance.source,
            type_args.join(", "),
            bits.join(", ")
        ));
        self.line(&format!(
            "evidence [{}]; captures [{}]; fails [{}]",
            evidence.join(", "),
            captures.join(", "),
            fails.join(", ")
        ));
        for (local, decl) in function.locals.iter().enumerate() {
            self.line(&format!(
                "local l{local} {}: {} {}",
                decl.name,
                self.type_name(decl.ty),
                match decl.ownership {
                    Ownership::Scalar => "scalar",
                    Ownership::Borrowed => "borrowed",
                    Ownership::Owned => "owned",
                }
            ));
        }
        self.block("body", &function.body);
        self.depth -= 1;
    }

    fn block(&mut self, label: &str, block: &Block) {
        let scope = match block.scope {
            ScopeKind::Source => "source",
            ScopeKind::Synthetic => "synthetic",
        };
        self.line(&format!("{label} {scope} {{"));
        self.depth += 1;
        for statement in &block.statements {
            match statement {
                Stmt::Let { local, value, .. } => self.expr(&format!("let l{} = ", local.0), value),
                Stmt::Do { value, .. } => self.expr("do ", value),
            }
        }
        match &block.end {
            BlockEnd::Yield(expr) => self.expr("yield ", expr),
            BlockEnd::TailCall(tail) => {
                let modes: Vec<String> = tail.arg_modes.iter().map(mode_text).collect();
                let call = self.call_text(&tail.call);
                let frontiers = if tail.frontiers.is_empty() {
                    String::new()
                } else {
                    let each: Vec<String> = tail
                        .frontiers
                        .iter()
                        .map(|frontier| match frontier {
                            Frontier::Whole => "whole".to_string(),
                            Frontier::Clean => "clean".to_string(),
                            Frontier::Appended(base) => format!("appended l{}", base.0),
                        })
                        .collect();
                    format!(" frontiers [{}]", each.join(", "))
                };
                self.line(&format!(
                    "tailcall {call} modes [{}]{frontiers}",
                    modes.join(", ")
                ));
            }
            BlockEnd::Fail {
                value,
                failure,
                exit,
                ..
            } => {
                let text = format!(
                    "fail {} as {} to {}",
                    operand(value),
                    self.type_name(*failure),
                    exit_text(exit)
                );
                self.line(&text);
            }
            BlockEnd::Unreachable(_) => self.line("unreachable"),
        }
        self.depth -= 1;
        self.line("}");
    }

    fn operands(&self, operands: &[Operand]) -> String {
        operands.iter().map(operand).collect::<Vec<_>>().join(", ")
    }

    fn evidence_list(&self, evidence: &[EvidenceRef]) -> String {
        evidence
            .iter()
            .map(evidence_text)
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn routes(&self, routes: &[FailRoute]) -> String {
        if routes.is_empty() {
            return String::new();
        }
        let routes: Vec<String> = routes
            .iter()
            .map(|route| {
                let action = match &route.action {
                    FailAction::Exit(exit) => exit_text(exit),
                    FailAction::Map {
                        mapper,
                        captures,
                        evidence,
                        mapped,
                        exit,
                        suspends,
                    } => format!(
                        "map f{} captures [{}] evidence [{}] as {} to {} suspends {suspends}",
                        mapper.0,
                        self.operands(captures),
                        self.evidence_list(evidence),
                        self.type_name(*mapped),
                        exit_text(exit)
                    ),
                };
                format!("{} => {action}", self.type_name(route.failure))
            })
            .collect();
        format!(" on_failure [{}]", routes.join("; "))
    }

    fn call_text(&self, call: &Call) -> String {
        let callee = match &call.callee {
            Callee::Function(function) => format!("f{}", function.0),
            Callee::Intrinsic(intrinsic) => format!("intrinsic {intrinsic:?}"),
            Callee::Closure(target) => format!("closure {}", operand(target)),
            Callee::Operation {
                capability,
                operation,
                handler,
            } => format!(
                "operation c{}.{} via {}",
                capability.0,
                operation,
                evidence_text(handler)
            ),
            Callee::Machine {
                machine,
                operation,
                handler,
            } => format!(
                "machine m{}.{} via {}",
                machine.0,
                machine_operation(*operation),
                evidence_text(handler)
            ),
        };
        let type_args = if call.type_args.is_empty() {
            String::new()
        } else {
            let names: Vec<String> = call
                .type_args
                .iter()
                .map(|ty| self.type_name(*ty))
                .collect();
            format!("<{}>", names.join(", "))
        };
        let mut text = format!("call {callee}{type_args}({})", self.operands(&call.args));
        if !call.evidence.is_empty() {
            text.push_str(&format!(
                " evidence [{}]",
                self.evidence_list(&call.evidence)
            ));
        }
        text.push_str(&format!(" -> {}", self.type_name(call.result)));
        text.push_str(&self.routes(&call.on_failure));
        if call.suspends {
            text.push_str(" suspends");
        }
        if !call.defects.is_empty() {
            let defects: Vec<&str> = call.defects.iter().map(|d| d.as_str()).collect();
            text.push_str(&format!(" defects [{}]", defects.join(", ")));
        }
        text
    }

    fn expr(&mut self, prefix: &str, expr: &Expr) {
        match expr {
            Expr::Switch(switch) => {
                self.line(&format!(
                    "{prefix}switch {}: {} -> {} {{",
                    operand(&switch.on),
                    self.type_name(switch.on_type),
                    self.type_name(switch.result)
                ));
                self.depth += 1;
                for case in &switch.cases {
                    self.block(&format!("case {}", case_test(&case.test)), &case.body);
                }
                if let Some(default) = &switch.default {
                    self.block("default", default);
                }
                self.depth -= 1;
                self.line("}");
            }
            Expr::If {
                condition,
                then,
                otherwise,
                result,
            } => {
                self.line(&format!(
                    "{prefix}if {} -> {} {{",
                    operand(condition),
                    self.type_name(*result)
                ));
                self.depth += 1;
                self.block("then", then);
                self.block("else", otherwise);
                self.depth -= 1;
                self.line("}");
            }
            Expr::Block(block) => self.block(&format!("{prefix}block"), block),
            Expr::With(with) => {
                let args = self.operands(&with.args);
                let evidence = self.evidence_list(&with.evidence);
                let routes = self.routes(&with.setup_failure);
                self.line(&format!(
                    "{prefix}with r{} h{}({args}) evidence [{evidence}]{routes} suspends {} -> {} {{",
                    with.region.0,
                    with.handler.0,
                    with.suspends,
                    self.type_name(with.result)
                ));
                self.depth += 1;
                self.block("body", &with.body);
                self.depth -= 1;
                self.line("}");
            }
            Expr::Catch(catch) => {
                let handled: Vec<String> =
                    catch.handled.iter().map(|t| self.type_name(*t)).collect();
                self.line(&format!(
                    "{prefix}catch r{} handled [{}] error {} -> {} {{",
                    catch.region.0,
                    handled.join(", "),
                    self.type_name(catch.error),
                    self.type_name(catch.result)
                ));
                self.depth += 1;
                self.block("body", &catch.body);
                self.depth -= 1;
                self.line("}");
            }
            Expr::Undecided {
                rule, operation, ..
            } => {
                self.line(&format!("{prefix}undecided {} {{", rule.as_str()));
                self.depth += 1;
                self.expr("", operation);
                self.depth -= 1;
                self.line("}");
            }
            other => {
                let text = self.simple_expr(other);
                self.line(&format!("{prefix}{text}"));
            }
        }
    }

    fn simple_expr(&self, expr: &Expr) -> String {
        match expr {
            Expr::Operand(value) => operand(value),
            Expr::Prim { op, args, defect } => {
                let defect = defect
                    .map(|site| format!(" defect {}", site.rule.as_str()))
                    .unwrap_or_default();
                format!("{} {}{defect}", self.prim_text(op), self.operands(args))
            }
            Expr::Record { ty, fields } => {
                format!("record {} ({})", self.type_name(*ty), self.operands(fields))
            }
            Expr::Variant {
                ty,
                variant,
                fields,
            } => format!(
                "variant {}#{variant} ({})",
                self.type_name(*ty),
                self.operands(fields)
            ),
            Expr::InjectUnion { ty, member, value } => format!(
                "inject {}#{member} ({})",
                self.type_name(*ty),
                operand(value)
            ),
            Expr::Field { value, ty, field } => {
                format!(
                    "field {}.{field} of {}",
                    operand(value),
                    self.type_name(*ty)
                )
            }
            Expr::TimeField { value, ty, field } => {
                format!(
                    "time field {}.{field} of {}",
                    operand(value),
                    self.type_name(*ty)
                )
            }
            Expr::VariantField {
                value,
                ty,
                variant,
                field,
            } => format!(
                "variant_field {}#{variant}.{field} of {}",
                operand(value),
                self.type_name(*ty)
            ),
            Expr::UnionMember { value, ty, member } => format!(
                "union_member {}#{member} of {}",
                operand(value),
                self.type_name(*ty)
            ),
            Expr::ArrayItem { value, ty, index } => {
                let index = match index {
                    ArrayIndex::FromFront(n) => format!("front {n}"),
                    ArrayIndex::FromBack(n) => format!("back {n}"),
                };
                format!(
                    "array_item {} {index} of {}",
                    operand(value),
                    self.type_name(*ty)
                )
            }
            Expr::ArraySlice {
                value,
                ty,
                skip_front,
                skip_back,
            } => format!(
                "array_slice {} skip {skip_front}..{skip_back} of {}",
                operand(value),
                self.type_name(*ty)
            ),
            Expr::MatchTemplate {
                value,
                pieces,
                result,
            } => {
                let pieces: Vec<String> = pieces
                    .iter()
                    .map(|piece| match piece {
                        TemplatePiece::Text(text) => format!("{text:?}"),
                        TemplatePiece::Capture => "_".to_string(),
                    })
                    .collect();
                format!(
                    "match_template {} [{}] -> {}",
                    operand(value),
                    pieces.join(" "),
                    self.type_name(*result)
                )
            }
            Expr::Array { ty, items } => {
                let items: Vec<String> = items
                    .iter()
                    .map(|item| match item {
                        Element::Item(value) => operand(value),
                        Element::Spread(value) => format!("...{}", operand(value)),
                    })
                    .collect();
                format!("array {} [{}]", self.type_name(*ty), items.join(", "))
            }
            Expr::Grow {
                op,
                ty,
                base,
                args,
                consumes,
            } => format!(
                "grow {} {} base {} args [{}] consumes {consumes}",
                match op {
                    GrowOp::Append => "append",
                    GrowOp::Prepend => "prepend",
                    GrowOp::Concat => "concat",
                    GrowOp::MapInsert => "map_insert",
                    GrowOp::SetInsert => "set_insert",
                },
                self.type_name(*ty),
                operand(base),
                self.operands(args)
            ),
            Expr::RecordUpdate {
                ty,
                base,
                fields,
                consumes,
            } => {
                let fields: Vec<String> = fields
                    .iter()
                    .map(|(index, value)| format!("{index}: {}", operand(value)))
                    .collect();
                format!(
                    "record_update {} base {} set [{}] consumes {consumes}",
                    self.type_name(*ty),
                    operand(base),
                    fields.join(", ")
                )
            }
            Expr::Map { ty, entries } => {
                let entries: Vec<String> = entries
                    .iter()
                    .map(|(key, value)| format!("{} => {}", operand(key), operand(value)))
                    .collect();
                format!("map {} [{}]", self.type_name(*ty), entries.join(", "))
            }
            Expr::Set { ty, items } => {
                format!("set {} [{}]", self.type_name(*ty), self.operands(items))
            }
            Expr::Interpolate { parts } => {
                let parts: Vec<String> = parts
                    .iter()
                    .map(|part| match part {
                        TextPart::Text(text) => format!("{text:?}"),
                        TextPart::Value { value, ty } => {
                            format!("{{{}: {}}}", operand(value), self.type_name(*ty))
                        }
                    })
                    .collect();
                format!("interpolate {}", parts.join(" "))
            }
            Expr::Closure {
                function,
                captures,
                evidence,
            } => format!(
                "closure f{} captures [{}] evidence [{}]",
                function.0,
                self.operands(captures),
                self.evidence_list(evidence)
            ),
            Expr::Call(call) => self.call_text(call),
            Expr::Check {
                suite,
                args,
                evidence,
                ..
            } => format!(
                "check suite {} ({}) evidence [{}]",
                suite.0,
                self.operands(args),
                self.evidence_list(evidence)
            ),
            Expr::Switch(_)
            | Expr::If { .. }
            | Expr::Block(_)
            | Expr::With(_)
            | Expr::Catch(_)
            | Expr::Undecided { .. } => String::new(),
        }
    }

    fn prim_text(&self, op: &PrimOp) -> String {
        match op {
            PrimOp::Equal(ty) => format!("eq<{}>", self.type_name(*ty)),
            PrimOp::NotEqual(ty) => format!("ne<{}>", self.type_name(*ty)),
            PrimOp::Less(ty) => format!("lt<{}>", self.type_name(*ty)),
            PrimOp::LessEqual(ty) => format!("le<{}>", self.type_name(*ty)),
            PrimOp::Greater(ty) => format!("gt<{}>", self.type_name(*ty)),
            PrimOp::GreaterEqual(ty) => format!("ge<{}>", self.type_name(*ty)),
            other => format!("{other:?}").to_lowercase(),
        }
    }
}

fn operand(value: &Operand) -> String {
    match value {
        Operand::Local { local, last_use } => {
            format!("l{}{}", local.0, if *last_use { "!" } else { "" })
        }
        Operand::Literal(literal) => match literal {
            Literal::Bool(value) => value.to_string(),
            Literal::Int(value) => format!("{value}i"),
            Literal::Float(value) => format!("{value:?}f"),
            Literal::Decimal(value) => format!("{value:?}"),
            Literal::String(value) => format!("{value:?}"),
            Literal::Unit => "()".to_string(),
            Literal::Time(value) => format!("{value:?}"),
        },
        Operand::Constant(constant) => format!("k{}", constant.0),
    }
}

fn evidence_text(evidence: &EvidenceRef) -> String {
    match evidence {
        EvidenceRef::Param(index) => format!("param {index}"),
        EvidenceRef::Installed(region) => format!("region {}", region.0),
    }
}

fn exit_text(exit: &FailExit) -> String {
    match exit {
        FailExit::Function => "function".to_string(),
        FailExit::Catch(region) => format!("catch r{}", region.0),
    }
}

fn mode_text(mode: &ArgMode) -> String {
    match mode {
        ArgMode::Scalar => "scalar".to_string(),
        ArgMode::Borrowed => "borrowed".to_string(),
        ArgMode::OwnedPassThrough => "owned_pass_through".to_string(),
        ArgMode::Fresh => "fresh".to_string(),
        ArgMode::Reuses(local) => format!("reuses l{}", local.0),
    }
}

fn case_test(test: &CaseTest) -> String {
    match test {
        CaseTest::Bool(value) => value.to_string(),
        CaseTest::Variant(index) => format!("variant {index}"),
        CaseTest::UnionMember(index) => format!("member {index}"),
        CaseTest::IntRange { low, high } => format!("{low}..={high}"),
        CaseTest::String(text) => format!("{text:?}"),
        CaseTest::ArrayLength { length, or_more } => {
            format!("length {length}{}", if *or_more { "+" } else { "" })
        }
    }
}

fn machine_operation(operation: MachineOperation) -> &'static str {
    match operation {
        MachineOperation::Start => "start",
        MachineOperation::Send => "send",
        MachineOperation::Wait => "wait",
        MachineOperation::Snapshot => "snapshot",
        MachineOperation::Done => "done",
    }
}

fn time_kind(kind: TimeKind) -> &'static str {
    match kind {
        TimeKind::Instant => "Instant",
        TimeKind::ZonedDateTime => "ZonedDateTime",
        TimeKind::DateTime => "DateTime",
        TimeKind::Date => "Date",
        TimeKind::Time => "Time",
        TimeKind::YearMonth => "YearMonth",
        TimeKind::MonthDay => "MonthDay",
        TimeKind::Duration => "Duration",
        TimeKind::TimeZone => "TimeZone",
    }
}

fn kind_text(kind: FunctionKind) -> String {
    match kind {
        FunctionKind::HandlerSetup(handler) => format!("HandlerSetup(h{})", handler.0),
        FunctionKind::Operation { handler, slot } => {
            format!("Operation(h{}, slot {slot})", handler.0)
        }
        FunctionKind::Cleanup(handler) => format!("Cleanup(h{})", handler.0),
        other => format!("{other:?}"),
    }
}

impl std::fmt::Display for Program {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&print_program(self))
    }
}
