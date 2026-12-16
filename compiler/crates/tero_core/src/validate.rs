use std::collections::{HashMap, HashSet};

use tero_library::{Intrinsic, host_defects};

mod frontier;
mod ownership;
mod regions;
use crate::{
    ArgMode, ArrayIndex, Block, BlockEnd, Call, Callee, CapabilityId, Case, CaseTest, Catch,
    Element, EvidenceRef, Expr, FailAction, FailExit, FailRoute, Function, FunctionId,
    FunctionKind, GrowOp, HandlerKind, Literal, LocalId, Operand, Ownership, Program, RegionId,
    Stmt, Switch, TimeKind, TypeId, TypeKind, With, host_operation_waits,
};

pub fn validate(program: &Program) -> Result<(), String> {
    let mut primitive = Vec::new();
    let mut signatures = HashMap::new();
    let mut scalars = Vec::with_capacity(program.types.len());
    for (i, definition) in program.types.iter().enumerate() {
        let id = TypeId(i as u32);
        scalars.push(scalar(program, id));
        match &definition.kind {
            TypeKind::Function { params, result } => {
                signatures.entry((params.as_slice(), *result)).or_insert(id);
            }
            kind @ (TypeKind::Int
            | TypeKind::Float
            | TypeKind::Decimal
            | TypeKind::Bool
            | TypeKind::Unit
            | TypeKind::String
            | TypeKind::Time(_))
                if !primitive.iter().any(|&(_, k)| k == kind) =>
            {
                primitive.push((id, kind));
            }
            _ => {}
        }
    }
    let mut closure_types = Vec::with_capacity(program.functions.len());
    let mut transfers = HashMap::new();
    let mut seen = HashSet::new();
    for (index, function) in program.functions.iter().enumerate() {
        for id in function.params.iter().chain(&function.captures) {
            if id.0 as usize >= function.locals.len() {
                return fail("parameter or capture is out of range");
            }
        }
        let signature = if function.kind == FunctionKind::FunctionValue {
            let key = (function.result, function.params.len());
            let unique = seen.insert(key);
            if function
                .params
                .iter()
                .any(|p| function.locals[p.0 as usize].ownership == Ownership::Owned)
            {
                if !unique {
                    return fail("indirect transfer has multiple possible targets");
                }
                transfers.insert(key, index);
            } else if transfers.contains_key(&key) {
                return fail("indirect transfer has multiple possible targets");
            }
            let params: Vec<_> = function
                .params
                .iter()
                .map(|p| function.locals[p.0 as usize].ty)
                .collect();
            signatures
                .get(&(params.as_slice(), function.result))
                .copied()
        } else {
            None
        };
        closure_types.push(signature);
    }
    Validator {
        program,
        primitive,
        closure_types,
        transfers,
        suspending: HashSet::new(),
        scalars,
    }
    .program()
}

pub(crate) fn scalar(program: &Program, ty: TypeId) -> bool {
    match &program.types[ty.0 as usize].kind {
        TypeKind::Bool
        | TypeKind::Int
        | TypeKind::Float
        | TypeKind::Decimal
        | TypeKind::Unit
        | TypeKind::Never => true,
        TypeKind::Time(t) => !matches!(t, TimeKind::ZonedDateTime | TimeKind::TimeZone),
        TypeKind::Sum { variants } => variants.iter().all(|v| v.fields.is_empty()),
        _ => false,
    }
}

pub(crate) fn flat(program: &Program, ty: TypeId, scalars: &[bool]) -> bool {
    let scalar = |t: TypeId| scalars[t.0 as usize];
    match &program.types[ty.0 as usize].kind {
        TypeKind::Array(t) | TypeKind::Set(t) => scalar(*t),
        TypeKind::Map(k, v) => scalar(*k) && scalar(*v),
        TypeKind::Record { fields } => fields.iter().all(|f| scalar(f.ty)),
        TypeKind::String => true,
        _ => false,
    }
}

struct Validator<'a> {
    program: &'a Program,
    primitive: Vec<(TypeId, &'a TypeKind)>,
    closure_types: Vec<Option<TypeId>>,
    transfers: HashMap<(TypeId, usize), usize>,
    suspending: HashSet<(CapabilityId, u32)>,
    scalars: Vec<bool>,
}

type Checked<T = ()> = Result<T, String>;

fn fail<T>(message: impl Into<String>) -> Checked<T> {
    Err(message.into())
}

impl Validator<'_> {
    fn kind_of(&self, ty: TypeId) -> &TypeKind {
        &self.program.types[ty.0 as usize].kind
    }

    fn returns_unit(&self, function: &Function) -> bool {
        self.program
            .types
            .get(function.result.0 as usize)
            .is_some_and(|ty| matches!(ty.kind, TypeKind::Unit))
    }

    fn find_type(&self, wanted: impl Fn(&TypeKind) -> bool) -> Option<TypeId> {
        self.primitive.iter().find_map(|(id, kind)| {
            work!(VALIDATION, 1);
            wanted(kind).then_some(*id)
        })
    }

    fn type_in_range(&self, ty: TypeId, what: &str) -> Checked {
        if (ty.0 as usize) < self.program.types.len() {
            Ok(())
        } else {
            fail(format!("{what}: type {} is out of range", ty.0))
        }
    }

    fn compatible(&self, actual: TypeId, expected: TypeId) -> bool {
        actual == expected
            || matches!(self.kind_of(actual), TypeKind::Never)
            || self.unbranded(actual) == self.unbranded(expected)
    }

    fn unbranded(&self, mut ty: TypeId) -> TypeId {
        while let Some((_, inner)) = self.program.brands.iter().find(|(brand, _)| *brand == ty) {
            ty = *inner;
        }
        ty
    }

    fn function_in_range(&self, id: FunctionId, what: &str) -> Checked {
        if (id.0 as usize) < self.program.functions.len() {
            Ok(())
        } else {
            fail(format!("{what}: function {} is out of range", id.0))
        }
    }

    fn program(mut self) -> Checked {
        let program = self.program;
        self.function_in_range(program.entry, "entry")?;
        if program.function(program.entry).kind != FunctionKind::Entry {
            return fail("entry function is not of kind Entry");
        }
        for definition in &program.types {
            self.type_definition(definition)?;
        }
        for capability in &program.capabilities {
            for operation in &capability.operations {
                for ty in operation
                    .params
                    .iter()
                    .chain(&operation.fails)
                    .chain(&operation.type_args)
                    .chain(std::iter::once(&operation.result))
                {
                    self.type_in_range(*ty, "operation")?;
                }
                for evidence in &operation.implicit_evidence {
                    if evidence.0 as usize >= program.capabilities.len() {
                        return fail("implicit evidence capability is out of range");
                    }
                }
            }
            let sorted = capability.operations.windows(2).all(|pair| {
                (pair[0].declaration_index, &pair[0].type_args)
                    <= (pair[1].declaration_index, &pair[1].type_args)
            });
            if !sorted {
                return fail(format!(
                    "capability {}: operations are not sorted by declaration index and type arguments",
                    capability.name
                ));
            }
        }
        for (index, handler) in program.handlers.iter().enumerate() {
            self.handler(index, handler)?;
        }
        for constant in &program.constants {
            self.type_in_range(constant.ty, "constant")?;
        }
        for test in &program.tests {
            self.function_in_range(test.function, "test")?;
            let function = program.function(test.function);
            if function.kind != FunctionKind::Test {
                return fail("a test function is not of kind Test");
            }
            if !function.params.is_empty() {
                return fail(format!("test {:?}: the test takes parameters", test.name));
            }
            if !function.captures.is_empty() {
                return fail(format!("test {:?}: the test captures locals", test.name));
            }
            if !function.evidence.is_empty() {
                return fail(format!("test {:?}: the test takes evidence", test.name));
            }
            if !self.returns_unit(function) {
                return fail(format!(
                    "test {:?}: the test does not return Unit",
                    test.name
                ));
            }
        }
        for suite in &program.suites {
            for ty in &suite.params {
                self.type_in_range(*ty, "suite")?;
            }
            for capability in &suite.needs {
                if capability.0 as usize >= program.capabilities.len() {
                    return fail(format!(
                        "suite {}: a needed capability is out of range",
                        suite.name
                    ));
                }
            }
            for case in &suite.cases {
                self.function_in_range(case.function, "suite case")?;
                let function = program.function(case.function);
                if function.kind != FunctionKind::SuiteCase {
                    return fail("a suite case function is not of kind SuiteCase");
                }
                if !function.captures.is_empty() {
                    return fail(format!(
                        "suite {}: the case {:?} captures locals",
                        suite.name, case.name
                    ));
                }
                if !self.returns_unit(function) {
                    return fail(format!(
                        "suite {}: the case {:?} does not return Unit",
                        suite.name, case.name
                    ));
                }
                if function.evidence != suite.needs {
                    return fail(format!(
                        "suite {}: the case {:?} takes other evidence than the suite needs",
                        suite.name, case.name
                    ));
                }
                if function.params.len() != suite.params.len() {
                    return fail(format!(
                        "suite {}: the case {:?} takes {} parameters, the suite {}",
                        suite.name,
                        case.name,
                        function.params.len(),
                        suite.params.len()
                    ));
                }
                for (param, expected) in function.params.iter().zip(&suite.params) {
                    let actual = function.locals.get(param.0 as usize).map(|local| local.ty);
                    if let Some(actual) = actual {
                        self.type_in_range(actual, "suite case parameter")?;
                    }
                    if !actual.is_some_and(|actual| self.compatible(actual, *expected)) {
                        return fail(format!(
                            "suite {}: the case {:?} takes a parameter of another type than the suite",
                            suite.name, case.name
                        ));
                    }
                }
            }
        }
        for machine in &program.machines {
            if machine.capability.0 as usize >= program.capabilities.len() {
                return fail("machine capability is out of range");
            }
        }
        let mut keys = HashSet::new();
        for (index, function) in program.functions.iter().enumerate() {
            if !keys.insert(&function.instance) {
                return fail(format!(
                    "f{index} {}: another function has the same instance key",
                    function.name
                ));
            }
        }
        let mut edges = vec![Vec::new(); program.functions.len()];
        let mut indirect = HashMap::new();
        let mut indirect_entries = HashSet::new();
        let mut constructions = vec![0usize; program.functions.len()];
        let mut local_calls_only = vec![0usize; program.functions.len()];
        let mut undecided = Vec::new();
        for (index, function) in program.functions.iter().enumerate() {
            let mut context = FunctionContext::new(index, function);
            self.function(&mut context)
                .map_err(|message| format!("f{index} {}: {message}", function.name))?;
            for id in context.closure_sites {
                work!(VALIDATION, 1);
                constructions[id.0 as usize] += 1;
            }
            for id in context.local_closures.into_values() {
                local_calls_only[id.0 as usize] += 1;
            }
            undecided.extend(context.undecided);
            for (result, arity) in context.indirect_calls {
                indirect_entries.insert((result, arity));
                let caller = *indirect.entry(result).or_insert(index);
                edges[index].push(caller);
                edges[caller].push(index);
            }
            for target in context.tail_targets {
                edges[index].push(target);
                edges[target].push(index);
            }
        }
        for (index, function) in program.functions.iter().enumerate() {
            if function.kind == FunctionKind::FunctionValue
                && let Some(&caller) = indirect.get(&function.result)
            {
                edges[index].push(caller);
                edges[caller].push(index);
            }
        }
        self.tail_groups(&edges)?;
        let mut declared: Vec<(usize, u32, u32)> = program
            .undecided
            .iter()
            .map(|use_| (use_.rule.index(), use_.span.start, use_.span.file.0))
            .collect();
        undecided.sort();
        declared.sort();
        if undecided != declared {
            return fail("Program.undecided does not list the Expr::Undecided nodes");
        }
        let carriers = regions::carriers(program, false);
        let effects = regions::carriers(program, true);
        let flat: Vec<_> = (0..program.types.len())
            .map(|i| flat(program, TypeId(i as u32), &self.scalars))
            .collect();
        for (index, function) in program.functions.iter().enumerate() {
            regions::check(function, &carriers)
                .map_err(|message| format!("f{index} {}: {message}", function.name))?;
            let indirect_entry = indirect_entries
                .contains(&(function.result, function.params.len()))
                && (constructions[index] == 0 || local_calls_only[index] != constructions[index]);
            let transfer_entry = self
                .transfers
                .get(&(function.result, function.params.len()))
                == Some(&index);
            if transfer_entry {
                let mut storage = function
                    .params
                    .iter()
                    .map(|p| &function.locals[p.0 as usize])
                    .filter(|p| p.ownership != Ownership::Scalar);
                if !function.captures.is_empty() || !function.evidence.is_empty() {
                    return fail("indirect transfer needs a capture-free target");
                }
                if !indirect_entry || constructions[index] == 0 {
                    return fail(
                        "indirect transfer needs a constructed target with an indirect entry",
                    );
                }
                if !function.fails.is_empty()
                    || function.suspends
                    || matches!(self.kind_of(function.result), TypeKind::Never)
                {
                    return fail(
                        "indirect transfer needs a synchronous, infallible target that can return",
                    );
                }
                if !storage.next().is_some_and(|p| flat[p.ty.0 as usize])
                    || storage.next().is_some()
                {
                    return fail("indirect transfer needs one flat parameter");
                }
            }
            ownership::check(
                program,
                function,
                &self.scalars,
                &flat,
                &effects,
                indirect_entry,
                transfer_entry,
            )
            .map_err(|message| format!("f{index} {}: {message}", function.name))?;
            frontier::check(program, function, &self.scalars)
                .map_err(|message| format!("f{index} {}: {message}", function.name))?;
        }
        Ok(())
    }

    fn type_definition(&self, definition: &crate::TypeDef) -> Checked {
        match &definition.kind {
            TypeKind::Record { fields } => {
                for field in fields {
                    self.type_in_range(field.ty, &definition.name)?;
                }
            }
            TypeKind::Sum { variants } => {
                for variant in variants {
                    for field in &variant.fields {
                        self.type_in_range(field.ty, &definition.name)?;
                    }
                }
            }
            TypeKind::Union { members } => {
                for member in members {
                    self.type_in_range(*member, &definition.name)?;
                    if !matches!(self.kind_of(*member), TypeKind::Sum { .. }) {
                        return fail(format!(
                            "union {} has a member that is not a sum type",
                            definition.name
                        ));
                    }
                }
            }
            TypeKind::Array(item) | TypeKind::Set(item) => {
                self.type_in_range(*item, &definition.name)?
            }
            TypeKind::Map(key, value) => {
                self.type_in_range(*key, &definition.name)?;
                self.type_in_range(*value, &definition.name)?;
            }
            TypeKind::Function { params, result } => {
                for ty in params {
                    self.type_in_range(*ty, &definition.name)?;
                }
                self.type_in_range(*result, &definition.name)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn handler(&mut self, index: usize, handler: &crate::Handler) -> Checked {
        let program = self.program;
        let Some(capability) = program.capabilities.get(handler.capability.0 as usize) else {
            return fail(format!("handler {index}: capability is out of range"));
        };
        match &handler.kind {
            HandlerKind::Defined {
                setup,
                environment,
                operations,
                cleanup,
            } => {
                self.type_in_range(*environment, "handler environment")?;
                self.function_in_range(*setup, "handler setup")?;
                if program.function(*setup).kind
                    != FunctionKind::HandlerSetup(crate::HandlerId(index as u32))
                {
                    return fail(format!("handler {index}: setup has the wrong kind"));
                }
                if operations.len() != capability.operations.len() {
                    return fail(format!(
                        "handler {index}: {} operation functions for {} slots",
                        operations.len(),
                        capability.operations.len()
                    ));
                }
                for (slot, function) in operations.iter().enumerate() {
                    self.function_in_range(*function, "handler operation")?;
                    if program.function(*function).suspends {
                        self.suspending.insert((handler.capability, slot as u32));
                    }
                    let expected = FunctionKind::Operation {
                        handler: crate::HandlerId(index as u32),
                        slot: slot as u32,
                    };
                    if program.function(*function).kind != expected {
                        return fail(format!(
                            "handler {index}: operation {slot} has the wrong kind"
                        ));
                    }
                }
                if let Some(cleanup) = cleanup {
                    self.function_in_range(*cleanup, "handler cleanup")?;
                    if program.function(*cleanup).kind
                        != FunctionKind::Cleanup(crate::HandlerId(index as u32))
                    {
                        return fail(format!("handler {index}: cleanup has the wrong kind"));
                    }
                }
            }
            HandlerKind::Host(host) => {
                if capability.host != Some(*host) {
                    return fail(format!(
                        "handler {index}: host handler for a capability that is not that host capability"
                    ));
                }
            }
            HandlerKind::MachineRun(machine) => {
                if machine.0 as usize >= program.machines.len() {
                    return fail(format!("handler {index}: machine is out of range"));
                }
            }
        }
        Ok(())
    }

    fn tail_groups(&self, edges: &[Vec<usize>]) -> Checked {
        work!(VALIDATION, edges.len());
        let mut groups = vec![None; edges.len()];
        let mut next = 0;
        for root in 0..edges.len() {
            if edges[root].is_empty() || groups[root].is_some() {
                continue;
            }
            let mut pending = vec![root];
            groups[root] = Some(next);
            while let Some(i) = pending.pop() {
                for &neighbor in &edges[i] {
                    work!(VALIDATION, 1);
                    if groups[neighbor].is_none() {
                        groups[neighbor] = Some(next);
                        pending.push(neighbor);
                    }
                }
            }
            next += 1;
        }
        for (i, (f, expected)) in self.program.functions.iter().zip(groups).enumerate() {
            if f.tail_group != expected {
                return fail(format!(
                    "f{i} {}: tail_group is {:?}, expected {expected:?}",
                    f.name, f.tail_group
                ));
            }
        }
        Ok(())
    }

    fn literal_type(&self, literal: &Literal) -> Checked<TypeId> {
        let found = match literal {
            Literal::Bool(_) => self.find_type(|k| matches!(k, TypeKind::Bool)),
            Literal::Int(_) => self.find_type(|k| matches!(k, TypeKind::Int)),
            Literal::Float(_) => self.find_type(|k| matches!(k, TypeKind::Float)),
            Literal::Decimal(_) => self.find_type(|k| matches!(k, TypeKind::Decimal)),
            Literal::String(_) => self.find_type(|k| matches!(k, TypeKind::String)),
            Literal::Unit => self.find_type(|k| matches!(k, TypeKind::Unit)),
            Literal::Time(value) => {
                let wanted = match value {
                    tero_base::TimeValue::Instant { .. } => TimeKind::Instant,
                    tero_base::TimeValue::ZonedDateTime { .. } => TimeKind::ZonedDateTime,
                    tero_base::TimeValue::DateTime(..) => TimeKind::DateTime,
                    tero_base::TimeValue::Date(_) => TimeKind::Date,
                    tero_base::TimeValue::Time(_) => TimeKind::Time,
                    tero_base::TimeValue::YearMonth { .. } => TimeKind::YearMonth,
                    tero_base::TimeValue::MonthDay { .. } => TimeKind::MonthDay,
                    tero_base::TimeValue::Duration(_) => TimeKind::Duration,
                    tero_base::TimeValue::TimeZone(_) => TimeKind::TimeZone,
                };
                self.find_type(|k| matches!(k, TypeKind::Time(kind) if *kind == wanted))
            }
        };
        found.ok_or_else(|| "a literal's type has no TypeDef".to_string())
    }

    fn function(&self, context: &mut FunctionContext) -> Checked {
        let function = context.function;
        self.type_in_range(function.result, "result")?;
        for ty in &function.fails {
            self.type_in_range(*ty, "fails")?;
        }
        for evidence in &function.evidence {
            if evidence.0 as usize >= self.program.capabilities.len() {
                return fail("evidence capability is out of range");
            }
        }
        for (index, decl) in function.locals.iter().enumerate() {
            work!(VALIDATION, 1);
            self.type_in_range(decl.ty, &format!("local l{index}"))?;
            let scalar = self.scalars[decl.ty.0 as usize];
            if scalar != (decl.ownership == Ownership::Scalar) {
                return fail(format!(
                    "local l{index} {} has ownership {:?} for a {} type",
                    decl.name,
                    decl.ownership,
                    if scalar { "scalar" } else { "non-scalar" }
                ));
            }
        }
        if !function.captures.is_empty() && function.kind != FunctionKind::FunctionValue {
            return fail("only a function value has captures");
        }
        let function_typed = function
            .params
            .iter()
            .filter(|p| {
                matches!(
                    self.kind_of(function.locals[p.0 as usize].ty),
                    TypeKind::Function { .. }
                )
            })
            .count();
        if function.instance.callback_suspends.len() != function_typed {
            return fail(format!(
                "callback_suspends has {} bits for {} function-typed parameters",
                function.instance.callback_suspends.len(),
                function_typed
            ));
        }
        for local in function.params.iter().chain(&function.captures) {
            if !context.define(*local) {
                return fail(format!("local l{} is defined twice", local.0));
            }
        }
        if function.body.scope != crate::ScopeKind::Source {
            return fail("the body of a function is a source scope");
        }
        let yielded = self.block(context, &function.body, true)?;
        if let Some(yielded) = yielded
            && !self.compatible(yielded, function.result)
        {
            return fail("the body yields a type other than the function result");
        }
        if context.needs_suspension && !function.suspends {
            return fail(
                "a call, with, check or mapper suspends but the function says it does not",
            );
        }
        Ok(())
    }

    fn operand_type(&self, context: &mut FunctionContext, operand: &Operand) -> Checked<TypeId> {
        context.used_as_value(operand);
        self.lookup_operand(context, operand)
    }

    fn lookup_operand(&self, context: &FunctionContext, operand: &Operand) -> Checked<TypeId> {
        work!(VALIDATION, 1);
        match operand {
            Operand::Local { local, .. } => {
                if !context.is_defined(*local) {
                    return fail(format!(
                        "local l{} is read outside its scope or before its definition",
                        local.0
                    ));
                }
                Ok(context.function.locals[local.0 as usize].ty)
            }
            Operand::Literal(literal) => self.literal_type(literal),
            Operand::Constant(constant) => self
                .program
                .constants
                .get(constant.0 as usize)
                .map(|c| c.ty)
                .ok_or_else(|| format!("constant {} is out of range", constant.0)),
        }
    }

    fn operand_is(
        &self,
        context: &mut FunctionContext,
        operand: &Operand,
        expected: TypeId,
        what: &str,
    ) -> Checked {
        let actual = self.operand_type(context, operand)?;
        if self.compatible(actual, expected) {
            Ok(())
        } else {
            fail(format!(
                "{what}: operand has type t{}, expected t{}",
                actual.0, expected.0
            ))
        }
    }

    fn evidence(&self, context: &FunctionContext, evidence: &EvidenceRef) -> Checked<CapabilityId> {
        match evidence {
            EvidenceRef::Param(index) => context
                .function
                .evidence
                .get(*index as usize)
                .copied()
                .ok_or_else(|| format!("evidence parameter {index} does not exist")),
            EvidenceRef::Installed(region) => context
                .installed
                .get(region)
                .copied()
                .ok_or_else(|| format!("region {} is not installed here", region.0)),
        }
    }

    fn block(
        &self,
        context: &mut FunctionContext,
        block: &Block,
        tail_ok: bool,
    ) -> Checked<Option<TypeId>> {
        work!(VALIDATION, block.statements.len() + 1);
        let mark = context.scope_mark();
        for statement in &block.statements {
            match statement {
                Stmt::Let { local, value, .. } => {
                    if local.0 as usize >= context.function.locals.len() {
                        return fail(format!("let of local l{} that is not declared", local.0));
                    }
                    let value_type = self.expr(context, value, false)?;
                    if let Expr::Closure { function, .. } = value {
                        context.local_closures.insert(*local, *function);
                    }
                    if !context.define(*local) {
                        return fail(format!("local l{} is defined twice", local.0));
                    }
                    if let Some(value_type) = value_type {
                        let declared = context.function.locals[local.0 as usize].ty;
                        if !self.compatible(value_type, declared) {
                            return fail(format!(
                                "local l{} has type t{}, its value has type t{}",
                                local.0, declared.0, value_type.0
                            ));
                        }
                    }
                }
                Stmt::Do { value, .. } => {
                    self.expr(context, value, false)?;
                }
            }
        }
        let result = match &block.end {
            BlockEnd::Yield(expr) => self.expr(context, expr, tail_ok)?,
            BlockEnd::TailCall(tail) => {
                if !tail_ok {
                    return fail(
                        "a tail call is not in tail position, or is under a with or catch",
                    );
                }
                self.tail_call(context, tail)?;
                None
            }
            BlockEnd::Fail {
                value,
                failure,
                exit,
                ..
            } => {
                self.operand_is(context, value, *failure, "fail")?;
                self.exit_accepts(context, exit, *failure)?;
                None
            }
            BlockEnd::Unreachable(_) => None,
        };
        context.scope_release(mark);
        Ok(result)
    }

    fn exit_accepts(&self, context: &FunctionContext, exit: &FailExit, failure: TypeId) -> Checked {
        match exit {
            FailExit::Function => {
                if context.failures.contains(&failure) {
                    Ok(())
                } else {
                    fail(format!(
                        "failure t{} leaves a function whose fails line lacks it",
                        failure.0
                    ))
                }
            }
            FailExit::Catch(region) => match context.catches.get(region) {
                Some(handled) if handled.contains(&failure) => Ok(()),
                Some(_) => fail(format!(
                    "failure t{} is not handled by catch region {}",
                    failure.0, region.0
                )),
                None => fail(format!("catch region {} is not enclosing", region.0)),
            },
        }
    }

    fn routes(
        &self,
        context: &mut FunctionContext,
        routes: &[FailRoute],
        expected: &[TypeId],
    ) -> Checked {
        let actual: Vec<TypeId> = routes.iter().map(|route| route.failure).collect();
        if actual != expected {
            return fail("on_failure has not one route per failure type of the callee, in order");
        }
        for route in routes {
            match &route.action {
                FailAction::Exit(exit) => self.exit_accepts(context, exit, route.failure)?,
                FailAction::Map {
                    mapper,
                    captures,
                    evidence,
                    mapped,
                    exit,
                    suspends,
                } => {
                    self.function_in_range(*mapper, "mapper")?;
                    context.closure_sites.push(*mapper);
                    let target = self.program.function(*mapper);
                    if target.kind != FunctionKind::FunctionValue {
                        return fail("a mapper is a function value");
                    }
                    if target.params.len() != 1
                        || target.locals[target.params[0].0 as usize].ty != route.failure
                    {
                        return fail("a mapper takes the failure as its one parameter");
                    }
                    if target.locals[target.params[0].0 as usize].ownership == Ownership::Owned {
                        return fail("a mapper cannot be an indirect transfer target");
                    }
                    if target.captures.len() != captures.len()
                        || target.evidence.len() != evidence.len()
                    {
                        return fail("a mapper's captures or evidence do not match its function");
                    }
                    for (operand, capture) in captures.iter().zip(&target.captures) {
                        self.operand_is(
                            context,
                            operand,
                            target.locals[capture.0 as usize].ty,
                            "mapper capture",
                        )?;
                    }
                    for (reference, capability) in evidence.iter().zip(&target.evidence) {
                        if self.evidence(context, reference)? != *capability {
                            return fail("a mapper's evidence is for another capability");
                        }
                    }
                    self.exit_accepts(context, exit, *mapped)?;
                    if target.result != *mapped {
                        return fail("a mapper gives the mapped failure type");
                    }
                    if target.suspends && !suspends {
                        return fail("Map.suspends is false for a mapper that suspends");
                    }
                    context.needs_suspension |= *suspends;
                }
            }
        }
        Ok(())
    }

    fn tail_call(&self, context: &mut FunctionContext, tail: &crate::TailCall) -> Checked {
        if let Callee::Closure(operand) = &tail.call.callee {
            context.used_as_value(operand);
            let key = (tail.call.result, tail.call.args.len());
            if let Some(&index) = self.transfers.get(&key) {
                let target = &self.program.functions[index];
                let ty = self.lookup_operand(context, operand)?;
                if context.function.suspends || tail.call.suspends {
                    return fail("indirect transfer requires a synchronous caller and call");
                }
                if tail.arg_modes.len() != target.params.len()
                    || !matches!(self.kind_of(ty), TypeKind::Function { params, .. }
                        if params.iter().copied().eq(target.params.iter().map(|p| target.locals[p.0 as usize].ty)))
                {
                    return fail("indirect transfer signature or modes do not match");
                }
                for ((mode, p), argument) in tail
                    .arg_modes
                    .iter()
                    .zip(&target.params)
                    .zip(&tail.call.args)
                {
                    if *mode == ArgMode::OwnedPassThrough
                        && self.lookup_operand(context, argument)? != target.locals[p.0 as usize].ty
                    {
                        return fail("indirect transfer changes the type of the owned parameter");
                    }
                    if !matches!(
                        (mode, target.locals[p.0 as usize].ownership),
                        (ArgMode::Scalar, Ownership::Scalar)
                            | (ArgMode::OwnedPassThrough, Ownership::Owned)
                    ) {
                        return fail("indirect transfer mode does not match the target parameter");
                    }
                }
            } else if !tail.arg_modes.is_empty() || !tail.frontiers.is_empty() {
                return fail("indirect transfer has no owned target");
            }
            self.type_in_range(tail.call.result, "indirect tail call")?;
            if tail.call.result != context.function.result
                && !matches!(self.kind_of(tail.call.result), TypeKind::Never)
            {
                return fail("an indirect tail call must return the enclosing result type");
            }
            context
                .indirect_calls
                .push((tail.call.result, tail.call.args.len()));
            return self.call(context, &tail.call);
        }
        let Callee::Function(target) = &tail.call.callee else {
            return fail("a tail call targets a function");
        };
        self.function_in_range(*target, "tail call")?;
        let target_function = self.program.function(*target);
        if target_function.fails != context.function.fails
            && tail
                .call
                .on_failure
                .iter()
                .any(|route| matches!(route.action, FailAction::Exit(_)))
        {
            return fail("a tail call between different failure lists must map each failure index");
        }
        if tail.arg_modes.len() != tail.call.args.len() {
            return fail("a tail call has one argument mode per argument");
        }
        context.tail_targets.push(target.0 as usize);
        self.call(context, &tail.call)
    }

    fn call(&self, context: &mut FunctionContext, call: &Call) -> Checked {
        self.type_in_range(call.result, "call")?;
        for ty in &call.defects {
            if crate::UNIVERSAL_DEFECTS.contains(ty) {
                return fail("Call.defects lists a universal defect");
            }
        }
        for argument in &call.args {
            self.operand_type(context, argument)?;
        }
        for evidence in &call.evidence {
            self.evidence(context, evidence)?;
        }
        if !call.type_args.is_empty() && !matches!(call.callee, Callee::Intrinsic(_)) {
            return fail("Call.type_args belongs to intrinsic calls");
        }
        match &call.callee {
            Callee::Function(id) => {
                self.function_in_range(*id, "call")?;
                let target = self.program.function(*id);
                if target.kind == FunctionKind::FunctionValue {
                    return fail("a function value is called through a closure");
                }
                if call.args.len() != target.params.len() {
                    return fail(format!(
                        "call to f{}: {} arguments for {} parameters",
                        id.0,
                        call.args.len(),
                        target.params.len()
                    ));
                }
                for (argument, param) in call.args.iter().zip(&target.params) {
                    self.operand_is(
                        context,
                        argument,
                        target.locals[param.0 as usize].ty,
                        "argument",
                    )?;
                }
                if call.evidence.len() != target.evidence.len() {
                    return fail(format!(
                        "call to f{}: evidence count differs from the callee",
                        id.0
                    ));
                }
                for (reference, capability) in call.evidence.iter().zip(&target.evidence) {
                    if self.evidence(context, reference)? != *capability {
                        return fail(format!(
                            "call to f{}: evidence is for another capability",
                            id.0
                        ));
                    }
                }
                if call.result != target.result {
                    return fail(format!(
                        "call to f{}: result type differs from the callee",
                        id.0
                    ));
                }
                self.routes(context, &call.on_failure, &target.fails)?;
                if target.suspends && !call.suspends {
                    return fail(format!(
                        "call to f{} suspends but the call says it does not",
                        id.0
                    ));
                }
                if !call.defects.is_empty() {
                    return fail("Call.defects belongs to intrinsic and host calls");
                }
            }
            Callee::Intrinsic(intrinsic) => {
                for ty in &call.type_args {
                    self.type_in_range(*ty, "intrinsic call type argument")?;
                }
                let entry = tero_library::INTRINSICS
                    .iter()
                    .find(|entry| entry.intrinsic == Intrinsic::Function(*intrinsic));
                let expected: Vec<_> = entry
                    .map(|entry| entry.defects.to_vec())
                    .unwrap_or_default();
                if call.defects != expected {
                    return fail(format!(
                        "intrinsic {intrinsic:?}: Call.defects is not the catalogue"
                    ));
                }
                let failures: Vec<TypeId> =
                    call.on_failure.iter().map(|route| route.failure).collect();
                self.routes(context, &call.on_failure, &failures)?;
            }
            Callee::Closure(operand) => {
                let ty = self.lookup_operand(context, operand)?;
                let TypeKind::Function { params, result } = self.kind_of(ty) else {
                    return fail("a closure call's callee is not of function type");
                };
                if params.len() != call.args.len() {
                    return fail("a closure call has the wrong number of arguments");
                }
                for (argument, param) in call.args.iter().zip(params) {
                    self.operand_is(context, argument, *param, "closure argument")?;
                }
                if *result != call.result {
                    return fail("a closure call's result differs from the function type");
                }
                if !call.on_failure.is_empty() || !call.evidence.is_empty() {
                    return fail("a closure call has no failure routes and no evidence");
                }
            }
            Callee::Operation {
                capability,
                operation,
                handler,
            } => {
                let Some(capability_def) = self.program.capabilities.get(capability.0 as usize)
                else {
                    return fail("operation call: capability is out of range");
                };
                let Some(signature) = capability_def.operations.get(*operation as usize) else {
                    return fail("operation call: slot is out of range");
                };
                if self.evidence(context, handler)? != *capability {
                    return fail("operation call: the handler evidence is for another capability");
                }
                if call.args.len() != signature.params.len() {
                    return fail("operation call: wrong number of arguments");
                }
                for (argument, param) in call.args.iter().zip(&signature.params) {
                    self.operand_is(context, argument, *param, "operation argument")?;
                }
                if call.result != signature.result {
                    return fail("operation call: result differs from the slot");
                }
                if call.evidence.len() != signature.implicit_evidence.len() {
                    return fail(
                        "operation call: evidence is not the implicit evidence of the slot",
                    );
                }
                for (reference, capability) in
                    call.evidence.iter().zip(&signature.implicit_evidence)
                {
                    if self.evidence(context, reference)? != *capability {
                        return fail("operation call: implicit evidence is for another capability");
                    }
                }
                self.routes(context, &call.on_failure, &signature.fails)?;
                let expected_defects: Vec<_> = capability_def
                    .host
                    .map(|host| host_defects(host).to_vec())
                    .unwrap_or_default();
                if call.defects != expected_defects {
                    return fail("operation call: Call.defects is not the host catalogue");
                }
                if let Some(host) = capability_def.host
                    && host_operation_waits(host, &signature.name)
                    && !call.suspends
                {
                    return fail(format!(
                        "host operation {} waits but the call does not suspend",
                        signature.name
                    ));
                }
                if !call.suspends && self.suspending.contains(&(*capability, *operation)) {
                    return fail(
                        "operation call: a handler's operation suspends but the call does not",
                    );
                }
            }
            Callee::Machine {
                machine, handler, ..
            } => {
                if machine.0 as usize >= self.program.machines.len() {
                    return fail("machine call: machine is out of range");
                }
                self.evidence(context, handler)?;
                let failures: Vec<_> = call.on_failure.iter().map(|route| route.failure).collect();
                self.routes(context, &call.on_failure, &failures)?;
            }
        }
        context.needs_suspension |= call.suspends;
        Ok(())
    }

    fn switch(
        &self,
        context: &mut FunctionContext,
        switch: &Switch,
        tail_ok: bool,
    ) -> Checked<Option<TypeId>> {
        self.operand_is(context, &switch.on, switch.on_type, "switch")?;
        self.type_in_range(switch.result, "switch")?;
        let kind = self.kind_of(switch.on_type);
        for Case { test, body } in &switch.cases {
            match (test, kind) {
                (CaseTest::Bool(_), TypeKind::Bool) => {}
                (CaseTest::Variant(index), TypeKind::Sum { variants }) => {
                    if *index as usize >= variants.len() {
                        return fail("switch case: variant is out of range");
                    }
                }
                (CaseTest::UnionMember(index), TypeKind::Union { members }) => {
                    if *index as usize >= members.len() {
                        return fail("switch case: union member is out of range");
                    }
                }
                (CaseTest::IntRange { low, high }, TypeKind::Int) => {
                    if low > high {
                        return fail("switch case: empty range");
                    }
                }
                (CaseTest::String(_), TypeKind::String) => {}
                (CaseTest::ArrayLength { .. }, TypeKind::Array(_)) => {}
                _ => return fail("switch case: the test does not fit the switched type"),
            }
            let yielded = self.block(context, body, tail_ok)?;
            if let Some(yielded) = yielded
                && !self.compatible(yielded, switch.result)
            {
                return fail("switch case: a case yields a type other than the result");
            }
        }
        if let Some(default) = &switch.default {
            let yielded = self.block(context, default, tail_ok)?;
            if let Some(yielded) = yielded
                && !self.compatible(yielded, switch.result)
            {
                return fail("switch default: yields a type other than the result");
            }
        } else if !self.exhaustive(kind, &switch.cases) {
            return fail("a switch with no default does not cover its type");
        }
        Ok(Some(switch.result))
    }

    fn exhaustive(&self, kind: &TypeKind, cases: &[Case]) -> bool {
        match kind {
            TypeKind::Bool => {
                cases.iter().any(|c| c.test == CaseTest::Bool(true))
                    && cases.iter().any(|c| c.test == CaseTest::Bool(false))
            }
            TypeKind::Sum { .. } | TypeKind::Union { .. } => {
                let size = match kind {
                    TypeKind::Sum { variants } => variants.len(),
                    TypeKind::Union { members } => members.len(),
                    _ => unreachable!(),
                };
                let covered: HashSet<_> = cases
                    .iter()
                    .filter_map(|case| match case.test {
                        CaseTest::Variant(i) | CaseTest::UnionMember(i) => Some(i),
                        _ => None,
                    })
                    .collect();
                covered.len() == size
            }
            TypeKind::Int => {
                let mut ranges: Vec<(i64, i64)> = cases
                    .iter()
                    .filter_map(|c| match c.test {
                        CaseTest::IntRange { low, high } => Some((low, high)),
                        _ => None,
                    })
                    .collect();
                ranges.sort();
                let mut next: i128 = i64::MIN as i128;
                for (low, high) in ranges {
                    if (low as i128) > next {
                        return false;
                    }
                    next = next.max(high as i128 + 1);
                }
                next > i64::MAX as i128
            }
            TypeKind::Array(_) => {
                let mut exact: HashSet<u32> = HashSet::new();
                let mut open_from: Option<u32> = None;
                for case in cases {
                    if let CaseTest::ArrayLength { length, or_more } = case.test {
                        if or_more {
                            open_from =
                                Some(open_from.map_or(length, |current| current.min(length)));
                        } else {
                            exact.insert(length);
                        }
                    }
                }
                match open_from {
                    Some(from) => (0..from).all(|length| exact.contains(&length)),
                    None => false,
                }
            }
            _ => false,
        }
    }

    fn with(&self, context: &mut FunctionContext, with: &With) -> Checked<Option<TypeId>> {
        let Some(handler) = self.program.handlers.get(with.handler.0 as usize) else {
            return fail("with: handler is out of range");
        };
        self.type_in_range(with.result, "with")?;
        if !context.regions.insert(with.region) {
            return fail(format!("region {} is used twice", with.region.0));
        }
        for evidence in &with.evidence {
            self.evidence(context, evidence)?;
        }
        let setup_failures: &[TypeId];
        match &handler.kind {
            HandlerKind::Defined { setup, .. } => {
                let setup = self.program.function(*setup);
                if with.args.len() != setup.params.len() {
                    return fail("with: wrong number of setup arguments");
                }
                for (argument, param) in with.args.iter().zip(&setup.params) {
                    self.operand_is(
                        context,
                        argument,
                        setup.locals[param.0 as usize].ty,
                        "with argument",
                    )?;
                }
                if with.evidence.len() != setup.evidence.len() {
                    return fail("with: evidence count differs from the setup");
                }
                for (reference, capability) in with.evidence.iter().zip(&setup.evidence) {
                    if self.evidence(context, reference)? != *capability {
                        return fail("with: setup evidence is for another capability");
                    }
                }
                setup_failures = &setup.fails;
                if let HandlerKind::Defined { cleanup, .. } = &handler.kind {
                    let waits = setup.suspends
                        || cleanup.is_some_and(|c| self.program.function(c).suspends);
                    if waits && !with.suspends {
                        return fail(
                            "with: the setup or cleanup suspends but With.suspends is false",
                        );
                    }
                }
            }
            HandlerKind::Host(_) | HandlerKind::MachineRun(_) => {
                for argument in &with.args {
                    self.operand_type(context, argument)?;
                }
                setup_failures = &[];
                if matches!(handler.kind, HandlerKind::MachineRun(_)) && !with.suspends {
                    return fail("with: the end of a machine region always suspends");
                }
            }
        }
        self.routes(context, &with.setup_failure, setup_failures)?;
        context.needs_suspension |= with.suspends;
        if with.body.scope != crate::ScopeKind::Source {
            return fail("a with body is a source scope");
        }
        context.installed.insert(with.region, handler.capability);
        let yielded = self.block(context, &with.body, false)?;
        context.installed.remove(&with.region);
        if let Some(yielded) = yielded
            && !self.compatible(yielded, with.result)
        {
            return fail("with: the body yields a type other than the result");
        }
        Ok(Some(with.result))
    }

    fn catch(&self, context: &mut FunctionContext, catch: &Catch) -> Checked<Option<TypeId>> {
        if !context.regions.insert(catch.region) {
            return fail(format!("region {} is used twice", catch.region.0));
        }
        self.type_in_range(catch.error, "catch")?;
        self.type_in_range(catch.result, "catch")?;
        for ty in &catch.handled {
            self.type_in_range(*ty, "catch")?;
        }
        if catch.body.scope != crate::ScopeKind::Source {
            return fail("a catch body is a source scope");
        }
        context
            .catches
            .insert(catch.region, catch.handled.iter().copied().collect());
        self.block(context, &catch.body, false)?;
        context.catches.remove(&catch.region);
        Ok(Some(catch.result))
    }

    fn expr(
        &self,
        context: &mut FunctionContext,
        expr: &Expr,
        tail_ok: bool,
    ) -> Checked<Option<TypeId>> {
        match expr {
            Expr::Operand(operand) => Ok(Some(self.operand_type(context, operand)?)),
            Expr::Prim { op, args, .. } => {
                for argument in args {
                    self.operand_type(context, argument)?;
                }
                use crate::PrimOp::*;
                let arity = match op {
                    IntNegate | FloatNegate | DecimalNegate | Not => 1,
                    _ => 2,
                };
                if args.len() != arity {
                    return fail(format!("{op:?} takes {arity} operands"));
                }
                Ok(match op {
                    IntAdd | IntSubtract | IntMultiply | IntDivide | IntNegate => {
                        self.find_type(|k| matches!(k, TypeKind::Int))
                    }
                    FloatAdd | FloatSubtract | FloatMultiply | FloatDivide | FloatNegate => {
                        self.find_type(|k| matches!(k, TypeKind::Float))
                    }
                    DecimalAdd | DecimalSubtract | DecimalMultiply | DecimalDivide
                    | DecimalNegate => self.find_type(|k| matches!(k, TypeKind::Decimal)),
                    _ => self.find_type(|k| matches!(k, TypeKind::Bool)),
                })
            }
            Expr::Record { ty, fields } => {
                let TypeKind::Record { fields: defs } = self.kind_of(*ty) else {
                    return fail("record value of a type that is not a record");
                };
                if defs.len() != fields.len() {
                    return fail("record value: wrong number of fields");
                }
                for (operand, def) in fields.iter().zip(defs) {
                    self.operand_is(context, operand, def.ty, "record field")?;
                }
                Ok(Some(*ty))
            }
            Expr::Variant {
                ty,
                variant,
                fields,
            } => {
                let TypeKind::Sum { variants } = self.kind_of(*ty) else {
                    return fail("variant value of a type that is not a sum");
                };
                let Some(def) = variants.get(*variant as usize) else {
                    return fail("variant value: variant is out of range");
                };
                if def.fields.len() != fields.len() {
                    return fail("variant value: wrong number of fields");
                }
                for (operand, field) in fields.iter().zip(&def.fields) {
                    self.operand_is(context, operand, field.ty, "variant field")?;
                }
                Ok(Some(*ty))
            }
            Expr::InjectUnion { ty, member, value } => {
                let TypeKind::Union { members } = self.kind_of(*ty) else {
                    return fail("inject into a type that is not a union");
                };
                let Some(member_type) = members.get(*member as usize) else {
                    return fail("inject: member is out of range");
                };
                self.operand_is(context, value, *member_type, "inject")?;
                Ok(Some(*ty))
            }
            Expr::Field { value, ty, field } => {
                let TypeKind::Record { fields } = self.kind_of(*ty) else {
                    return fail("field read of a type that is not a record");
                };
                let Some(def) = fields.get(*field as usize) else {
                    return fail("field read: field is out of range");
                };
                self.operand_is(context, value, *ty, "field read")?;
                Ok(Some(def.ty))
            }
            Expr::TimeField { value, ty, field } => {
                let TypeKind::Time(kind) = self.kind_of(*ty) else {
                    return fail("time field read of a type that is not a time type");
                };
                let Some(def) = crate::time_kind_fields(*kind).get(*field as usize) else {
                    return fail("time field read: field is out of range");
                };
                self.operand_is(context, value, *ty, "time field read")?;
                Ok(match def.kind {
                    tero_library::FieldKind::Int => self.find_type(|k| matches!(k, TypeKind::Int)),
                    tero_library::FieldKind::Bool => {
                        self.find_type(|k| matches!(k, TypeKind::Bool))
                    }
                    tero_library::FieldKind::String => {
                        self.find_type(|k| matches!(k, TypeKind::String))
                    }
                    tero_library::FieldKind::TimeZone => {
                        self.find_type(|k| matches!(k, TypeKind::Time(TimeKind::TimeZone)))
                    }
                })
            }
            Expr::VariantField {
                value,
                ty,
                variant,
                field,
            } => {
                let TypeKind::Sum { variants } = self.kind_of(*ty) else {
                    return fail("variant field read of a type that is not a sum");
                };
                let Some(def) = variants
                    .get(*variant as usize)
                    .and_then(|v| v.fields.get(*field as usize))
                else {
                    return fail("variant field read: out of range");
                };
                self.operand_is(context, value, *ty, "variant field read")?;
                Ok(Some(def.ty))
            }
            Expr::UnionMember { value, ty, member } => {
                let TypeKind::Union { members } = self.kind_of(*ty) else {
                    return fail("union member read of a type that is not a union");
                };
                let Some(member_type) = members.get(*member as usize) else {
                    return fail("union member read: out of range");
                };
                self.operand_is(context, value, *ty, "union member read")?;
                Ok(Some(*member_type))
            }
            Expr::ArrayItem { value, ty, index } => {
                let TypeKind::Array(item) = self.kind_of(*ty) else {
                    return fail("array item read of a type that is not an array");
                };
                let _ = match index {
                    ArrayIndex::FromFront(n) | ArrayIndex::FromBack(n) => n,
                };
                self.operand_is(context, value, *ty, "array item read")?;
                Ok(Some(*item))
            }
            Expr::ArraySlice { value, ty, .. } => {
                if !matches!(self.kind_of(*ty), TypeKind::Array(_)) {
                    return fail("array slice of a type that is not an array");
                }
                self.operand_is(context, value, *ty, "array slice")?;
                Ok(Some(*ty))
            }
            Expr::MatchTemplate { value, result, .. } => {
                let string = self.find_type(|k| matches!(k, TypeKind::String));
                if let Some(string) = string {
                    self.operand_is(context, value, string, "match_template")?;
                }
                self.type_in_range(*result, "match_template")?;
                Ok(Some(*result))
            }
            Expr::Array { ty, items } => {
                let TypeKind::Array(item) = self.kind_of(*ty) else {
                    return fail("array value of a type that is not an array");
                };
                for element in items {
                    match element {
                        Element::Item(operand) => {
                            self.operand_is(context, operand, *item, "array item")?
                        }
                        Element::Spread(operand) => {
                            self.operand_is(context, operand, *ty, "array spread")?
                        }
                    }
                }
                Ok(Some(*ty))
            }
            Expr::Grow {
                op, ty, base, args, ..
            } => {
                self.operand_is(context, base, *ty, "grow base")?;
                match (op, self.kind_of(*ty)) {
                    (GrowOp::Append | GrowOp::Prepend, TypeKind::Array(item)) => {
                        if args.len() != 1 {
                            return fail("append and prepend take one item");
                        }
                        self.operand_is(context, &args[0], *item, "grow item")?;
                    }
                    (GrowOp::Concat, TypeKind::Array(_)) => {
                        if args.len() != 1 {
                            return fail("concat takes one array");
                        }
                        self.operand_is(context, &args[0], *ty, "grow concat")?;
                    }
                    (GrowOp::Concat, TypeKind::String) => {
                        if args.len() != 1 {
                            return fail("concat takes one string");
                        }
                        self.operand_is(context, &args[0], *ty, "grow concat")?;
                    }
                    (GrowOp::MapInsert, TypeKind::Map(key, value)) => {
                        if args.len() != 2 {
                            return fail("map_insert takes a key and a value");
                        }
                        self.operand_is(context, &args[0], *key, "map key")?;
                        self.operand_is(context, &args[1], *value, "map value")?;
                    }
                    (GrowOp::SetInsert, TypeKind::Set(item)) => {
                        if args.len() != 1 {
                            return fail("set_insert takes one item");
                        }
                        self.operand_is(context, &args[0], *item, "set item")?;
                    }
                    _ => return fail("grow: the operation does not fit the collection type"),
                }
                Ok(Some(*ty))
            }
            Expr::RecordUpdate {
                ty, base, fields, ..
            } => {
                let TypeKind::Record { fields: defs } = self.kind_of(*ty) else {
                    return fail("record update of a type that is not a record");
                };
                self.operand_is(context, base, *ty, "record update base")?;
                let mut seen = HashSet::new();
                for (index, operand) in fields {
                    let Some(def) = defs.get(*index as usize) else {
                        return fail("record update: field is out of range");
                    };
                    if !seen.insert(*index) {
                        return fail("record update: a field is set twice");
                    }
                    self.operand_is(context, operand, def.ty, "record update field")?;
                }
                Ok(Some(*ty))
            }
            Expr::Map { ty, entries } => {
                let TypeKind::Map(key, value) = self.kind_of(*ty) else {
                    return fail("map value of a type that is not a map");
                };
                for (entry_key, entry_value) in entries {
                    self.operand_is(context, entry_key, *key, "map key")?;
                    self.operand_is(context, entry_value, *value, "map value")?;
                }
                Ok(Some(*ty))
            }
            Expr::Set { ty, items } => {
                let TypeKind::Set(item) = self.kind_of(*ty) else {
                    return fail("set value of a type that is not a set");
                };
                for operand in items {
                    self.operand_is(context, operand, *item, "set item")?;
                }
                Ok(Some(*ty))
            }
            Expr::Interpolate { parts } => {
                for part in parts {
                    if let crate::TextPart::Value { value, ty } = part {
                        self.operand_is(context, value, *ty, "interpolation")?;
                    }
                }
                Ok(self.find_type(|k| matches!(k, TypeKind::String)))
            }
            Expr::Closure {
                function,
                captures,
                evidence,
            } => {
                self.function_in_range(*function, "closure")?;
                context.closure_sites.push(*function);
                let target = self.program.function(*function);
                if target.kind != FunctionKind::FunctionValue {
                    return fail("a closure makes a function value");
                }
                if captures.len() != target.captures.len() {
                    return fail("closure: wrong number of captures");
                }
                for (operand, capture) in captures.iter().zip(&target.captures) {
                    self.operand_is(
                        context,
                        operand,
                        target.locals[capture.0 as usize].ty,
                        "closure capture",
                    )?;
                }
                if evidence.len() != target.evidence.len() {
                    return fail("closure: wrong number of evidence entries");
                }
                for (reference, capability) in evidence.iter().zip(&target.evidence) {
                    if self.evidence(context, reference)? != *capability {
                        return fail("closure: evidence is for another capability");
                    }
                }
                Ok(self.closure_types[function.0 as usize])
            }
            Expr::Call(call) => {
                self.call(context, call)?;
                Ok(Some(call.result))
            }
            Expr::Switch(switch) => self.switch(context, switch, tail_ok),
            Expr::If {
                condition,
                then,
                otherwise,
                result,
            } => {
                if let Some(bool_type) = self.find_type(|k| matches!(k, TypeKind::Bool)) {
                    self.operand_is(context, condition, bool_type, "if condition")?;
                }
                for block in [then, otherwise] {
                    let yielded = self.block(context, block, tail_ok)?;
                    if let Some(yielded) = yielded
                        && !self.compatible(yielded, *result)
                    {
                        return fail("if: a branch yields a type other than the result");
                    }
                }
                Ok(Some(*result))
            }
            Expr::Block(block) => self.block(context, block, tail_ok),
            Expr::With(with) => self.with(context, with),
            Expr::Catch(catch) => self.catch(context, catch),
            Expr::Check {
                suite,
                args,
                evidence,
                ..
            } => {
                let Some(definition) = self.program.suites.get(suite.0 as usize) else {
                    return fail("check: suite is out of range");
                };
                if !matches!(
                    context.function.kind,
                    FunctionKind::Test | FunctionKind::SuiteCase
                ) {
                    return fail("check: only a test or a suite case checks a suite");
                }
                if args.len() != definition.params.len() {
                    return fail(format!(
                        "check: suite {} takes {} arguments, the check gives {}",
                        definition.name,
                        definition.params.len(),
                        args.len()
                    ));
                }
                for (argument, param) in args.iter().zip(&definition.params) {
                    self.operand_is(context, argument, *param, "check argument")?;
                }
                context.needs_suspension |= definition.cases.iter().any(|case| {
                    self.program
                        .functions
                        .get(case.function.0 as usize)
                        .is_some_and(|function| function.suspends)
                });
                if evidence.len() != definition.needs.len() {
                    return fail(format!(
                        "check: suite {} needs {} capabilities, the check gives {} evidence",
                        definition.name,
                        definition.needs.len(),
                        evidence.len()
                    ));
                }
                for (reference, capability) in evidence.iter().zip(&definition.needs) {
                    if self.evidence(context, reference)? != *capability {
                        return fail(format!(
                            "check: evidence is for another capability than suite {} needs",
                            definition.name
                        ));
                    }
                }
                Ok(None)
            }
            Expr::Undecided {
                rule,
                span,
                operation,
            } => {
                context
                    .undecided
                    .push((rule.index(), span.start, span.file.0));
                self.expr(context, operation, false)
            }
        }
    }
}

struct FunctionContext<'a> {
    function: &'a Function,
    defined: Vec<LocalId>,
    in_scope: HashSet<LocalId>,
    ever_defined: HashSet<LocalId>,
    tail_targets: Vec<usize>,
    indirect_calls: Vec<(TypeId, usize)>,
    closure_sites: Vec<FunctionId>,
    local_closures: HashMap<LocalId, FunctionId>,
    regions: HashSet<RegionId>,
    installed: HashMap<RegionId, CapabilityId>,
    catches: HashMap<RegionId, HashSet<TypeId>>,
    failures: HashSet<TypeId>,
    needs_suspension: bool,
    undecided: Vec<(usize, u32, u32)>,
}

impl<'a> FunctionContext<'a> {
    fn new(_index: usize, function: &'a Function) -> FunctionContext<'a> {
        FunctionContext {
            function,
            defined: Vec::new(),
            in_scope: HashSet::new(),
            ever_defined: HashSet::new(),
            tail_targets: Vec::new(),
            indirect_calls: Vec::new(),
            closure_sites: Vec::new(),
            local_closures: HashMap::new(),
            regions: HashSet::new(),
            installed: HashMap::new(),
            catches: HashMap::new(),
            failures: function.fails.iter().copied().collect(),
            needs_suspension: false,
            undecided: Vec::new(),
        }
    }

    fn used_as_value(&mut self, operand: &Operand) {
        if let Operand::Local { local, .. } = operand {
            self.local_closures.remove(local);
        }
    }

    fn define(&mut self, local: LocalId) -> bool {
        if !self.ever_defined.insert(local) {
            return false;
        }
        self.defined.push(local);
        self.in_scope.insert(local);
        true
    }

    fn is_defined(&self, local: LocalId) -> bool {
        self.in_scope.contains(&local)
    }

    fn scope_mark(&self) -> usize {
        self.defined.len()
    }

    fn scope_release(&mut self, mark: usize) {
        for local in self.defined.drain(mark..) {
            self.in_scope.remove(&local);
        }
    }
}
