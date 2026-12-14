use std::collections::HashMap;
use std::rc::Rc;

use tero_ast::visit::{Visit, walk_expr};
use tero_ast::{
    Arm, ArrayItem, Binder, Block, Body, Call, ConstantDecl, Expr, ExprKind, FieldInit, Item,
    Literal, Name, Program, Stmt, TextPart,
};
use tero_base::{Diagnostic, Origin, SourceMap, Span, Value, text};
use tero_library::Intrinsic;
use tero_resolve::{DefId, DefKind, LocalId, Res, Resolved};
use tero_types::{CallTarget, FieldInfo, FieldRef, Ty, TypeDefKind, TypedProgram};

use super::failure::{Failure, Outcome};
use super::{form, library, ops, time};
use crate::CheckInput;

const DEPTH_LIMIT: usize = 64;

pub(super) struct Output {
    pub(super) diagnostics: Vec<Diagnostic>,
    pub(super) values: Vec<(DefId, Value)>,
}

pub(super) fn run<'a>(input: &'a CheckInput<'a>, typed: &'a TypedProgram) -> Output {
    let mut machine = Machine::new(input, typed);
    machine.find_cycles();
    for def in machine.user_constants() {
        let _ = machine.constant(def);
    }
    machine.finish()
}

enum Flow<'a> {
    Done(Rt<'a>),
    Tail(DefId, Vec<Rt<'a>>),
}

#[derive(Clone)]
pub(super) enum Rt<'a> {
    Value(Value),
    Closure(Rc<Closure<'a>>),
}

pub(super) struct Closure<'a> {
    params: &'a [Binder],
    body: &'a Body,
    env: Env<'a>,
}

pub(super) type Env<'a> = HashMap<LocalId, Rt<'a>>;

enum State {
    Running,
    Done(Value),
    Failed,
}

#[derive(Clone, Copy)]
pub(super) struct Shapes {
    pub(super) some: u32,
    pub(super) none: u32,
    pub(super) less: u32,
    pub(super) equal: u32,
    pub(super) greater: u32,
}

pub(super) struct Machine<'a> {
    pub(super) program: &'a Program,
    pub(super) resolved: &'a Resolved,
    pub(super) sources: &'a SourceMap,
    pub(super) typed: &'a TypedProgram,
    pub(super) shapes: Shapes,
    states: HashMap<DefId, State>,
    order: Vec<DefId>,
    diagnostics: Vec<Diagnostic>,
    depth: usize,
    library_depth: usize,
    site: Span,
    pipe: Vec<Rt<'a>>,
}

fn variant_index(typed: &TypedProgram, def: Option<DefId>, name: &str, fallback: u32) -> u32 {
    let Some(TypeDefKind::Sum(variants)) = def
        .and_then(|def| typed.type_defs.get(&def))
        .map(|info| &info.kind)
    else {
        return fallback;
    };
    variants
        .iter()
        .position(|variant| variant.name == name)
        .map_or(fallback, |index| index as u32)
}

struct ReferenceFinder<'r> {
    resolved: &'r Resolved,
    found: Vec<(DefId, Span)>,
}

impl ReferenceFinder<'_> {
    fn note(&mut self, name: &Name) {
        if let Some(Res::Def(def)) = self.resolved.res(name.id)
            && self.resolved.def(def).kind == DefKind::Constant
        {
            self.found.push((def, name.span));
        }
    }

    fn note_fields(&mut self, fields: &[FieldInit]) {
        for field in fields {
            if let FieldInit::Field { name, value: None } = field {
                self.note(name);
            }
        }
    }
}

impl Visit for ReferenceFinder<'_> {
    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Name(name) => self.note(name),
            ExprKind::Literal(Literal::String(text)) => {
                for part in &text.parts {
                    if let TextPart::Interpolation { root, .. } = part {
                        self.note(root);
                    }
                }
            }
            ExprKind::Record { fields, .. } => self.note_fields(fields),
            ExprKind::Variant {
                fields: Some(fields),
                ..
            } => self.note_fields(fields),
            _ => {}
        }
    }
}

struct ErrorTypeFinder<'r> {
    typed: &'r TypedProgram,
    found: bool,
}

impl Visit for ErrorTypeFinder<'_> {
    fn expr(&mut self, expr: &Expr) {
        let sound = self
            .typed
            .expr_types
            .get(&expr.id)
            .is_some_and(|ty| !matches!(self.typed.types.get(*ty), Ty::Error));
        self.found |= !sound;
    }
}

impl<'a> Machine<'a> {
    fn new(input: &'a CheckInput<'a>, typed: &'a TypedProgram) -> Machine<'a> {
        let builtins = typed.builtins;
        let option = builtins.map(|builtins| builtins.option);
        let ordering = builtins.map(|builtins| builtins.ordering);
        Machine {
            program: input.program,
            resolved: input.resolved,
            sources: input.sources,
            typed,
            shapes: Shapes {
                some: variant_index(typed, option, "Some", 0),
                none: variant_index(typed, option, "None", 1),
                less: variant_index(typed, ordering, "Less", 0),
                equal: variant_index(typed, ordering, "Equal", 1),
                greater: variant_index(typed, ordering, "Greater", 2),
            },
            states: HashMap::new(),
            order: Vec::new(),
            diagnostics: Vec::new(),
            depth: 0,
            library_depth: 0,
            site: Span::start_of(input.sources.project_file().id),
            pipe: Vec::new(),
        }
    }

    fn finish(self) -> Output {
        let mut states = self.states;
        let values = self
            .order
            .into_iter()
            .filter_map(|def| match states.remove(&def) {
                Some(State::Done(value)) => Some((def, value)),
                _ => None,
            })
            .collect();
        Output {
            diagnostics: self.diagnostics,
            values,
        }
    }

    fn user_constants(&self) -> Vec<DefId> {
        self.resolved
            .defs
            .iter()
            .filter(|def| {
                def.kind == DefKind::Constant && self.sources.get(def.file).origin == Origin::User
            })
            .map(|def| def.id)
            .collect()
    }

    fn constant_decl(&self, def: DefId) -> Option<&'a ConstantDecl> {
        let reference = self.resolved.def(def).item;
        match self
            .program
            .files
            .get(reference.file_index as usize)?
            .items
            .get(reference.item_index as usize)?
        {
            Item::Constant(decl) => Some(decl),
            _ => None,
        }
    }

    fn function_decl(&self, def: DefId) -> Option<&'a tero_ast::FunctionDecl> {
        let reference = self.resolved.def(def).item;
        match self
            .program
            .files
            .get(reference.file_index as usize)?
            .items
            .get(reference.item_index as usize)?
        {
            Item::Function(decl) => Some(decl),
            _ => None,
        }
    }

    pub(super) fn is_prelude(&self, def: DefId) -> bool {
        self.sources
            .get(self.resolved.def(def).file)
            .path
            .starts_with("#prelude")
    }

    fn find_cycles(&mut self) {
        let constants: Vec<DefId> = self
            .resolved
            .defs
            .iter()
            .filter(|def| def.kind == DefKind::Constant)
            .map(|def| def.id)
            .collect();
        let mut dependencies: HashMap<DefId, Vec<(DefId, Span)>> = HashMap::new();
        for def in &constants {
            if let Some(decl) = self.constant_decl(*def) {
                let mut finder = ReferenceFinder {
                    resolved: self.resolved,
                    found: Vec::new(),
                };
                walk_expr(&mut finder, &decl.value);
                dependencies.insert(*def, finder.found);
            }
        }
        let mut finished: Vec<DefId> = Vec::new();
        for def in constants {
            let mut path = Vec::new();
            self.visit_cycles(def, &dependencies, &mut path, &mut finished);
        }
    }

    fn visit_cycles(
        &mut self,
        def: DefId,
        dependencies: &HashMap<DefId, Vec<(DefId, Span)>>,
        path: &mut Vec<DefId>,
        finished: &mut Vec<DefId>,
    ) {
        if finished.contains(&def) {
            return;
        }
        path.push(def);
        for (target, span) in dependencies.get(&def).into_iter().flatten() {
            if let Some(start) = path.iter().position(|member| member == target) {
                let names: Vec<&str> = path[start..]
                    .iter()
                    .map(|member| self.resolved.def(*member).name.as_str())
                    .collect();
                self.diagnostics.push(Diagnostic::rule(
                    tero_rules::bindings::constant::COMPILE_TIME,
                    *span,
                    format!(
                        "the constants {} refer to each other in a cycle",
                        names.join(", ")
                    ),
                ));
                for member in &path[start..] {
                    self.states.insert(*member, State::Failed);
                }
            } else {
                self.visit_cycles(*target, dependencies, path, finished);
            }
        }
        path.pop();
        finished.push(def);
    }

    pub(super) fn constant(&mut self, def: DefId) -> Outcome<Value> {
        match self.states.get(&def) {
            Some(State::Done(value)) => return Ok(value.clone()),
            Some(State::Failed | State::Running) => return Err(Failure::reported()),
            None => {}
        }
        let Some(decl) = self.constant_decl(def) else {
            self.states.insert(def, State::Failed);
            return Err(Failure::reported());
        };
        self.states.insert(def, State::Running);
        let saved_site = self.site;
        let saved_library = std::mem::take(&mut self.library_depth);
        let saved_pipe = std::mem::take(&mut self.pipe);
        let result = self.compute(decl);
        let failed_at = self.site;
        self.site = saved_site;
        self.library_depth = saved_library;
        self.pipe = saved_pipe;
        match result {
            Ok(value) => {
                self.states.insert(def, State::Done(value.clone()));
                self.order.push(def);
                Ok(value)
            }
            Err(failure) => {
                self.states.insert(def, State::Failed);
                if let Some(diagnostic) = failure.into_diagnostic(failed_at) {
                    self.diagnostics.push(diagnostic);
                }
                Err(Failure::reported())
            }
        }
    }

    fn compute(&mut self, decl: &'a ConstantDecl) -> Outcome<Value> {
        let mut finder = ErrorTypeFinder {
            typed: self.typed,
            found: false,
        };
        walk_expr(&mut finder, &decl.value);
        if finder.found {
            return Err(Failure::reported());
        }
        let violations = form::check(self, &decl.value);
        for (span, message) in violations.unlisted {
            self.diagnostics.push(Diagnostic::unsupported(
                tero_rules::bindings::constant::VALUE,
                span,
                &message,
            ));
        }
        if !violations.broken.is_empty() {
            for (span, message) in violations.broken {
                self.diagnostics.push(Diagnostic::rule(
                    tero_rules::bindings::constant::VALUE,
                    span,
                    message,
                ));
            }
            return Err(Failure::reported());
        }
        self.site = decl.value.span;
        let mut env = Env::new();
        let result = self.eval(&decl.value, &mut env)?;
        self.value_of(result)
    }

    pub(super) fn at(&mut self, span: Span) {
        if self.library_depth == 0 {
            self.site = span;
        }
    }

    pub(super) fn value_of(&self, rt: Rt<'a>) -> Outcome<Value> {
        match rt {
            Rt::Value(value) => Ok(value),
            Rt::Closure(_) => Err(Failure::unsupported(
                "a function value held in the data of a constant",
            )),
        }
    }

    fn lookup(&mut self, name: &Name, env: &Env<'a>) -> Outcome<Rt<'a>> {
        match self.resolved.res(name.id) {
            Some(Res::Local(local)) => env.get(&local).cloned().ok_or_else(Failure::reported),
            Some(Res::Def(def)) if self.resolved.def(def).kind == DefKind::Constant => {
                self.constant(def).map(Rt::Value)
            }
            _ => Err(Failure::reported()),
        }
    }

    pub(super) fn bind(&self, name: &Name, value: Rt<'a>, env: &mut Env<'a>) {
        if let Some(local) = self.resolved.binders.get(&name.id) {
            env.insert(*local, value);
        }
    }

    pub(super) fn eval(&mut self, expr: &'a Expr, env: &mut Env<'a>) -> Outcome<Rt<'a>> {
        self.at(expr.span);
        match &expr.kind {
            ExprKind::Literal(literal) => self.literal(literal, env).map(Rt::Value),
            ExprKind::Name(name) => self.lookup(name, env),
            ExprKind::Placeholder => self.pipe.last().cloned().ok_or_else(Failure::reported),
            ExprKind::Paren(inner) => self.eval(inner, env),
            ExprKind::Unary { op, operand } => {
                let operand = self.eval(operand, env)?;
                let operand = self.value_of(operand)?;
                self.at(expr.span);
                ops::unary(*op, operand).map(Rt::Value)
            }
            ExprKind::Binary {
                op, left, right, ..
            } => self.binary(expr, *op, left, right, env),
            ExprKind::Pipe { head, steps } => {
                let mut current = self.eval(head, env)?;
                for step in steps {
                    self.pipe.push(current);
                    let next = self.eval(step, env);
                    self.pipe.pop();
                    current = next?;
                }
                Ok(current)
            }
            ExprKind::Call(call) => self.call(expr, call, env),
            ExprKind::Field { base, field } => {
                let base = self.eval(base, env)?;
                let base = self.value_of(base)?;
                let reference = self
                    .typed
                    .fields
                    .get(&field.id)
                    .copied()
                    .ok_or_else(Failure::reported)?;
                self.at(expr.span);
                self.project(base, reference).map(Rt::Value)
            }
            ExprKind::Record {
                type_name, fields, ..
            } => self.record(type_name, fields, env).map(Rt::Value),
            ExprKind::Variant {
                variant, fields, ..
            } => self.variant(variant, fields.as_deref(), env).map(Rt::Value),
            ExprKind::Array(items) => self.array(items, env).map(Rt::Value),
            ExprKind::Map(entries) => {
                let mut built: Vec<(Value, Value)> = Vec::new();
                for entry in entries {
                    let key = self.eval(&entry.key, env)?;
                    let key = self.value_of(key)?;
                    let value = self.eval(&entry.value, env)?;
                    let value = self.value_of(value)?;
                    self.at(expr.span);
                    for (existing, _) in &built {
                        if ops::equal(existing, &key)? {
                            return Err(Failure::undecided(
                                tero_rules::types::map::DUPLICATE,
                                "a map value whose keys are equal",
                            ));
                        }
                    }
                    built.push((key, value));
                }
                Ok(Rt::Value(Value::Map(built)))
            }
            ExprKind::Set(items) => {
                let mut built: Vec<Value> = Vec::new();
                for item in items {
                    let item = self.eval(item, env)?;
                    let item = self.value_of(item)?;
                    self.at(expr.span);
                    for existing in &built {
                        if ops::equal(existing, &item)? {
                            return Err(Failure::undecided(
                                tero_rules::types::map::DUPLICATE,
                                "a set value whose items are equal",
                            ));
                        }
                    }
                    built.push(item);
                }
                Ok(Rt::Value(Value::Set(built)))
            }
            ExprKind::Function { params, body } => Ok(Rt::Closure(Rc::new(Closure {
                params,
                body,
                env: env.clone(),
            }))),
            ExprKind::Match(matched) => {
                let mut scrutinees = Vec::new();
                for scrutinee in &matched.scrutinees {
                    let value = self.eval(scrutinee, env)?;
                    scrutinees.push(self.value_of(value)?);
                }
                match self.select_arm(matched, &scrutinees, env)? {
                    Some(arm) => self.body(&arm.body, env),
                    None => {
                        self.at(expr.span);
                        Err(Failure::compile_time("no arm of the match fits the value"))
                    }
                }
            }
            ExprKind::Fail(_) => Err(Failure::compile_time("the call fails")),
            ExprKind::Try { call, otherwise } => match otherwise {
                None => self.eval(call, env),
                Some(_) => Err(Failure::unsupported("`try` with `else` in a constant")),
            },
            ExprKind::With { .. }
            | ExprKind::Catch { .. }
            | ExprKind::CatchBlock(_)
            | ExprKind::Transition(_)
            | ExprKind::Reject(_) => Err(Failure::unsupported("this form in a constant")),
        }
    }

    fn binary(
        &mut self,
        expr: &'a Expr,
        op: tero_ast::BinaryOp,
        left: &'a Expr,
        right: &'a Expr,
        env: &mut Env<'a>,
    ) -> Outcome<Rt<'a>> {
        let first = self.eval(left, env)?;
        let first = self.value_of(first)?;
        match (op, &first) {
            (tero_ast::BinaryOp::And, Value::Bool(false)) => return Ok(Rt::Value(first)),
            (tero_ast::BinaryOp::Or, Value::Bool(true)) => return Ok(Rt::Value(first)),
            (tero_ast::BinaryOp::And | tero_ast::BinaryOp::Or, _) => {
                return self.eval(right, env);
            }
            _ => {}
        }
        let second = self.eval(right, env)?;
        let second = self.value_of(second)?;
        self.at(expr.span);
        ops::binary(op, first, second).map(Rt::Value)
    }

    fn literal(&mut self, literal: &'a Literal, env: &Env<'a>) -> Outcome<Value> {
        Ok(match literal {
            Literal::Int { magnitude } => Value::Int(
                i64::try_from(*magnitude)
                    .map_err(|_| Failure::compile_time("the Int literal is outside the range"))?,
            ),
            Literal::Float(value) => Value::Float(*value),
            Literal::Decimal(value) => {
                if !tero_base::decimal::is_valid(*value) {
                    return Err(Failure::unsupported_for(
                        tero_rules::types::decimal::PRECISION,
                        "a Decimal literal whose scale is above 28",
                    ));
                }
                Value::Decimal(*value)
            }
            Literal::Bool(value) => Value::Bool(*value),
            Literal::Unit => Value::Unit,
            Literal::Time(value) => Value::Time(value.clone()),
            Literal::String(literal_text) => {
                let mut out = String::new();
                for part in &literal_text.parts {
                    match part {
                        TextPart::Text(piece) => out.push_str(piece),
                        TextPart::Interpolation { root, fields, .. } => {
                            let root_value = self.lookup(root, env)?;
                            let mut current = self.value_of(root_value)?;
                            for field in fields {
                                let reference = self
                                    .typed
                                    .fields
                                    .get(&field.id)
                                    .copied()
                                    .ok_or_else(Failure::reported)?;
                                current = self.project(current, reference)?;
                            }
                            out.push_str(&interpolated(&current)?);
                        }
                    }
                }
                Value::String(out)
            }
        })
    }

    fn project(&self, base: Value, reference: FieldRef) -> Outcome<Value> {
        let info = self
            .typed
            .type_defs
            .get(&reference.owner)
            .ok_or_else(Failure::reported)?;
        match (&info.kind, base) {
            (TypeDefKind::Record(_), Value::Record(fields)) => fields
                .into_iter()
                .nth(reference.index as usize)
                .ok_or_else(Failure::reported),
            (TypeDefKind::Brand(_), inner) => Ok(inner),
            (TypeDefKind::Intrinsic, Value::Time(time)) => {
                let Some(Intrinsic::Type(kind)) = self.resolved.def(reference.owner).intrinsic
                else {
                    return Err(Failure::reported());
                };
                time::field(&time, kind, reference.index as usize)
            }
            _ => Err(Failure::reported()),
        }
    }

    pub(super) fn field_infos(
        &self,
        owner: DefId,
        variant: Option<u32>,
    ) -> Outcome<Vec<FieldInfo>> {
        let info = self
            .typed
            .type_defs
            .get(&owner)
            .ok_or_else(Failure::reported)?;
        match (&info.kind, variant) {
            (TypeDefKind::Record(fields), None) => Ok(fields.clone()),
            (TypeDefKind::Brand(inner), None) => Ok(vec![FieldInfo {
                name: "value".to_string(),
                ty: *inner,
            }]),
            (TypeDefKind::Sum(variants), Some(index)) => Ok(variants
                .get(index as usize)
                .and_then(|variant| variant.fields.clone())
                .unwrap_or_default()),
            _ => Err(Failure::reported()),
        }
    }

    fn build_fields(
        &mut self,
        infos: &[FieldInfo],
        inits: &'a [FieldInit],
        env: &mut Env<'a>,
    ) -> Outcome<Vec<Value>> {
        let mut slots: Vec<Option<Value>> = vec![None; infos.len()];
        for init in inits {
            match init {
                FieldInit::Spread { value, .. } => {
                    let base = self.eval(value, env)?;
                    match self.value_of(base)? {
                        Value::Record(fields) => {
                            for (slot, field) in slots.iter_mut().zip(fields) {
                                *slot = Some(field);
                            }
                        }
                        inner => {
                            if let Some(slot) = slots.first_mut() {
                                *slot = Some(inner);
                            }
                        }
                    }
                }
                FieldInit::Field { name, value } => {
                    let index = infos
                        .iter()
                        .position(|info| info.name == name.text)
                        .ok_or_else(Failure::reported)?;
                    let evaluated = match value {
                        Some(value) => self.eval(value, env)?,
                        None => self.lookup(name, env)?,
                    };
                    slots[index] = Some(self.value_of(evaluated)?);
                }
            }
        }
        slots
            .into_iter()
            .map(|slot| slot.ok_or_else(Failure::reported))
            .collect()
    }

    fn record(
        &mut self,
        type_name: &'a Name,
        fields: &'a [FieldInit],
        env: &mut Env<'a>,
    ) -> Outcome<Value> {
        let Some(Res::Def(def)) = self.resolved.res(type_name.id) else {
            return Err(Failure::reported());
        };
        let infos = self.field_infos(def, None)?;
        let mut values = self.build_fields(&infos, fields, env)?;
        let is_brand = matches!(
            self.typed.type_defs.get(&def).map(|info| &info.kind),
            Some(TypeDefKind::Brand(_))
        );
        if is_brand {
            return values.pop().ok_or_else(Failure::reported);
        }
        Ok(Value::Record(values))
    }

    fn variant(
        &mut self,
        variant: &'a Name,
        fields: Option<&'a [FieldInit]>,
        env: &mut Env<'a>,
    ) -> Outcome<Value> {
        let Some(Res::Def(def)) = self.resolved.res(variant.id) else {
            return Err(Failure::reported());
        };
        let DefKind::Variant { parent, index } = self.resolved.def(def).kind else {
            return Err(Failure::reported());
        };
        let infos = self.field_infos(parent, Some(index))?;
        let values = match fields {
            Some(inits) => self.build_fields(&infos, inits, env)?,
            None => Vec::new(),
        };
        Ok(Value::Variant {
            index,
            fields: values,
        })
    }

    fn array(&mut self, items: &'a [ArrayItem], env: &mut Env<'a>) -> Outcome<Value> {
        let mut built = Vec::new();
        for item in items {
            match item {
                ArrayItem::Item(item) => {
                    let value = self.eval(item, env)?;
                    built.push(self.value_of(value)?);
                }
                ArrayItem::Spread { value, .. } => {
                    let spread = self.eval(value, env)?;
                    match self.value_of(spread)? {
                        Value::Array(more) => built.extend(more),
                        _ => return Err(Failure::reported()),
                    }
                }
            }
        }
        Ok(Value::Array(built))
    }

    fn select_arm(
        &mut self,
        matched: &'a tero_ast::MatchExpr,
        scrutinees: &[Value],
        env: &mut Env<'a>,
    ) -> Outcome<Option<&'a Arm>> {
        'arms: for arm in &matched.arms {
            for (pattern, value) in arm.patterns.iter().zip(scrutinees) {
                if !self.matches(pattern, value, env)? {
                    continue 'arms;
                }
            }
            if let Some(guard) = &arm.guard {
                let guard = self.eval(guard, env)?;
                if self.value_of(guard)? != Value::Bool(true) {
                    continue 'arms;
                }
            }
            return Ok(Some(arm));
        }
        Ok(None)
    }

    fn body(&mut self, body: &'a Body, env: &mut Env<'a>) -> Outcome<Rt<'a>> {
        match body {
            Body::Expr(expr) => self.eval(expr, env),
            Body::Block(block) => self.block(block, env),
        }
    }

    fn statement(&mut self, statement: &'a Stmt, env: &mut Env<'a>) -> Outcome<()> {
        match statement {
            Stmt::Let(binding) => {
                let value = self.body(&binding.value, env)?;
                let value = self.value_of(value)?;
                if !self.matches(&binding.pattern, &value, env)? {
                    return Err(Failure::compile_time("the pattern of a let does not fit"));
                }
            }
            Stmt::With(_) => return Err(Failure::unsupported("`with` in a constant")),
            Stmt::Fail { span, .. } => {
                self.at(*span);
                return Err(Failure::compile_time("the call fails"));
            }
            Stmt::Expr(expr) => {
                self.eval(expr, env)?;
            }
            Stmt::Return { .. } => {}
        }
        Ok(())
    }

    fn block(&mut self, block: &'a Block, env: &mut Env<'a>) -> Outcome<Rt<'a>> {
        let mut result = Rt::Value(Value::Unit);
        for statement in &block.statements {
            match statement {
                Stmt::Return { value, .. } => result = self.eval(value, env)?,
                other => self.statement(other, env)?,
            }
        }
        Ok(result)
    }

    fn block_tail(&mut self, block: &'a Block, env: &mut Env<'a>) -> Outcome<Flow<'a>> {
        let mut result = Flow::Done(Rt::Value(Value::Unit));
        for statement in &block.statements {
            match statement {
                Stmt::Return { value, .. } => result = self.tail(value, env)?,
                other => self.statement(other, env)?,
            }
        }
        Ok(result)
    }

    fn body_tail(&mut self, body: &'a Body, env: &mut Env<'a>) -> Outcome<Flow<'a>> {
        match body {
            Body::Expr(expr) => self.tail(expr, env),
            Body::Block(block) => self.block_tail(block, env),
        }
    }

    fn tail(&mut self, expr: &'a Expr, env: &mut Env<'a>) -> Outcome<Flow<'a>> {
        match &expr.kind {
            ExprKind::Paren(inner) => self.tail(inner, env),
            ExprKind::Match(matched) => {
                self.at(expr.span);
                let mut scrutinees = Vec::new();
                for scrutinee in &matched.scrutinees {
                    let value = self.eval(scrutinee, env)?;
                    scrutinees.push(self.value_of(value)?);
                }
                match self.select_arm(matched, &scrutinees, env)? {
                    Some(arm) => self.body_tail(&arm.body, env),
                    None => {
                        self.at(expr.span);
                        Err(Failure::compile_time("no arm of the match fits the value"))
                    }
                }
            }
            ExprKind::Call(call) => {
                let info = self
                    .typed
                    .calls
                    .get(&expr.id)
                    .ok_or_else(Failure::reported)?;
                match info.target {
                    CallTarget::Function(def) => {
                        let mut args = Vec::with_capacity(call.args.len());
                        for arg in &call.args {
                            args.push(self.eval(arg, env)?);
                        }
                        self.at(expr.span);
                        Ok(Flow::Tail(def, args))
                    }
                    _ => self.eval(expr, env).map(Flow::Done),
                }
            }
            _ => self.eval(expr, env).map(Flow::Done),
        }
    }

    fn call(&mut self, expr: &'a Expr, call: &'a Call, env: &mut Env<'a>) -> Outcome<Rt<'a>> {
        let info = self
            .typed
            .calls
            .get(&expr.id)
            .ok_or_else(Failure::reported)?;
        let mut args = Vec::with_capacity(call.args.len());
        for arg in &call.args {
            args.push(self.eval(arg, env)?);
        }
        self.at(expr.span);
        match info.target {
            CallTarget::Function(def) => self.call_function(def, args),
            CallTarget::Value(local) => {
                let callee = env.get(&local).cloned().ok_or_else(Failure::reported)?;
                self.call_value(callee, args)
            }
            CallTarget::Operation { .. } | CallTarget::Machine { .. } => Err(Failure::value(
                "a constant can't use a capability operation or a machine",
            )),
        }
    }

    fn call_value(&mut self, callee: Rt<'a>, args: Vec<Rt<'a>>) -> Outcome<Rt<'a>> {
        let Rt::Closure(closure) = callee else {
            return Err(Failure::reported());
        };
        self.enter()?;
        let mut env = closure.env.clone();
        for (param, arg) in closure.params.iter().zip(args) {
            if let Binder::Name(name) = param {
                self.bind(name, arg, &mut env);
            }
        }
        let result = self.body(closure.body, &mut env);
        self.leave();
        result
    }

    fn enter(&mut self) -> Outcome<()> {
        if self.depth >= DEPTH_LIMIT {
            return Err(Failure::unsupported("a call chain this deep in a constant"));
        }
        self.depth += 1;
        self.library_depth += 1;
        Ok(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
        self.library_depth -= 1;
    }

    fn call_function(&mut self, def: DefId, args: Vec<Rt<'a>>) -> Outcome<Rt<'a>> {
        if !self.is_prelude(def) {
            return Err(Failure::value("a constant can't call a user function"));
        }
        self.enter()?;
        let result = self.run_function(def, args);
        self.leave();
        result
    }

    fn run_function(&mut self, first: DefId, first_args: Vec<Rt<'a>>) -> Outcome<Rt<'a>> {
        let mut def = first;
        let mut args = first_args;
        loop {
            if let Some(Intrinsic::Function(function)) = self.resolved.def(def).intrinsic {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.value_of(arg)?);
                }
                return library::call(self, function, values).map(Rt::Value);
            }
            let decl = self.function_decl(def).ok_or_else(Failure::reported)?;
            let body = decl.body.as_ref().ok_or_else(|| {
                Failure::unsupported(format!(
                    "`{}` has no compile-time implementation",
                    decl.name.text
                ))
            })?;
            let mut env = Env::new();
            for (param, arg) in decl.params.iter().zip(args) {
                if let Binder::Name(name) = &param.binder {
                    self.bind(name, arg, &mut env);
                }
            }
            match self.block_tail(body, &mut env)? {
                Flow::Done(value) => return Ok(value),
                Flow::Tail(next, next_args) => {
                    def = next;
                    args = next_args;
                }
            }
        }
    }
}

fn interpolated(value: &Value) -> Outcome<String> {
    text::interpolation_text(value).map_err(|error| match error {
        text::TextError::NotPrintable => Failure::reported(),
        text::TextError::Float(_) => Failure::unsupported_for(
            tero_rules::lexical::interpolation::TEXT,
            "the text of a Float whose form the Reference doesn't fix",
        ),
    })
}
