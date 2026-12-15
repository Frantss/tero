use std::collections::HashMap;

use tero_ast::Binder;
use tero_ast::{Item, Stmt, TestStmt};
use tero_base::{BuildMode, Origin, Roots};
use tero_core::{
    CapabilityId, Function, FunctionId, FunctionKind, Handler, HandlerKind, InstanceKey, Program,
    ScopeKind, TestEntry, TypeId, TypeKind,
};
use tero_library::Intrinsic;
use tero_resolve::DefKind;

use crate::LowerInput;
use crate::finish::remap_slots;
use crate::function::FnLower;
use crate::handlers::lower_pending_operations;
use crate::roots::root_every_declaration;
use crate::state::{LowerError, Lowered, Lowering, Oracle, Subst, Work, internal, unsupported};
use crate::suspension::{ClosureFacts, apply};

pub fn lower_program(input: &LowerInput) -> Result<Program, LowerError> {
    let mut oracle = Oracle::default();
    loop {
        let (program, nodes, signatures) = lower_once(input, &oracle)?;
        let before = (oracle.closure_nodes.len(), oracle.signatures.len());
        oracle.closure_nodes.extend(nodes);
        oracle.signatures.extend(signatures);
        if (oracle.closure_nodes.len(), oracle.signatures.len()) == before {
            return Ok(program);
        }
    }
}

type Outcome = (Program, Vec<tero_ast::NodeId>, Vec<String>);

fn queue_tests(l: &mut Lowering) -> Vec<TestEntry> {
    let BuildMode::Tests { integration } = l.input.mode else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for def in &l.input.resolved.defs {
        if def.kind != DefKind::Test || l.input.sources.get(def.file).origin != Origin::User {
            continue;
        }
        let Item::Test(decl) = l.item(def.id) else {
            continue;
        };
        if decl.integration && !integration {
            continue;
        }
        let id = l.reserve_function(None);
        l.queue.push_back(Work::Test { id, def: def.id });
        entries.push(TestEntry {
            name: decl.name.clone(),
            integration: decl.integration,
            function: id,
            span: decl.span,
        });
    }
    entries
}

fn lower_once(input: &LowerInput, oracle: &Oracle) -> Lowered<Outcome> {
    let mut l = Lowering::new(input, oracle);
    l.load_reachable()?;
    let Some(main) = input.resolved.main else {
        return internal("the program has no main function");
    };
    let entry = l.reserve_function(None);
    l.instances.insert(
        InstanceKey {
            source: l.qualified_name(main),
            type_args: Vec::new(),
            callback_suspends: Vec::new(),
        },
        entry,
    );
    l.queue.push_back(Work::Declared {
        id: entry,
        def: main,
        type_args: Vec::new(),
        bits: Vec::new(),
    });
    if input.roots == Roots::Every {
        root_every_declaration(&mut l)?;
    }
    let tests = queue_tests(&mut l);
    loop {
        while let Some(work) = l.queue.pop_front() {
            match work {
                Work::Declared {
                    id,
                    def,
                    type_args,
                    bits,
                } => lower_declared(&mut l, id, def, type_args, bits, id == entry)?,
                Work::Test { id, def } => lower_test(&mut l, id, def)?,
            }
        }
        let operations = lower_pending_operations(&mut l)?;
        let machines = crate::machines::lower_pending_machines(&mut l)?;
        if !operations && !machines && l.queue.is_empty() {
            break;
        }
    }
    assemble(l, entry, tests)
}

fn lower_declared(
    l: &mut Lowering,
    id: FunctionId,
    def: tero_resolve::DefId,
    type_args: Vec<TypeId>,
    bits: Vec<bool>,
    entry: bool,
) -> Lowered<()> {
    let decl = l.function_decl(def)?;
    let Some(body) = &decl.body else {
        return internal(format!("function {} has no body", decl.name.text));
    };
    let typed = l.input.typed;
    let Some(signature) = typed.signatures.get(&def) else {
        return internal(format!("function {} has no signature", decl.name.text));
    };
    let subst = Subst::of(def, type_args.clone());
    let source = l.qualified_name(def);
    let mut f = FnLower::new(l, def, id, source.clone(), subst.clone(), bits.clone());
    let needs = f.l.capability_set(&signature.needs);
    f.providers = needs
        .iter()
        .enumerate()
        .map(|(position, capability)| (*capability, tero_core::EvidenceRef::Param(position as u32)))
        .collect();
    let mut params = Vec::new();
    let mut callback_position = 0;
    for (position, param) in decl.params.iter().enumerate() {
        let ty = f.l.ty(signature.params[position], &subst)?;
        let (text, span) = match &param.binder {
            Binder::Name(name) => (name.text.clone(), name.span),
            Binder::Wildcard(span) => ("_".to_string(), *span),
        };
        let local = f.declare(&text, ty, span);
        if let Binder::Name(name) = &param.binder
            && let Some(source_local) = f.l.input.resolved.binders.get(&name.id).copied()
        {
            f.env.insert(
                source_local,
                tero_core::Operand::Local {
                    local,
                    last_use: false,
                },
            );
        }
        if matches!(f.l.types[ty.0 as usize].kind, TypeKind::Function { .. }) {
            f.callback_params.insert(local, callback_position);
            callback_position += 1;
        }
        params.push(local);
    }
    let result = f.l.ty(signature.result, &subst)?;
    let fails = f.l.failures_in_order(&signature.fails, &subst)?;
    f.tail_failures = Some(fails.clone());
    let block = f.lower_block(body, ScopeKind::Source, true, result)?;
    let locals = std::mem::take(&mut f.builder.locals);
    let function = Function {
        name: if type_args.is_empty() {
            source.clone()
        } else {
            let names: Vec<String> = type_args.iter().map(|t| l.type_label(*t)).collect();
            format!("{source}<{}>", names.join(", "))
        },
        instance: InstanceKey {
            source,
            type_args,
            callback_suspends: bits,
        },
        kind: if entry {
            FunctionKind::Entry
        } else {
            FunctionKind::Declared
        },
        span: decl.span,
        params,
        captures: Vec::new(),
        evidence: needs,
        result,
        fails,
        suspends: false,
        tail_group: None,
        locals,
        body: block,
    };
    l.functions[id.0 as usize] = Some(function);
    Ok(())
}

fn lower_test(l: &mut Lowering, id: FunctionId, def: tero_resolve::DefId) -> Lowered<()> {
    let Item::Test(decl) = l.item(def) else {
        return internal(format!("definition {} is not a test", l.def(def).name));
    };
    let mut statements: Vec<Stmt> = Vec::new();
    for statement in &decl.body.statements {
        match statement {
            TestStmt::Stmt(stmt) => statements.push(stmt.clone()),
            TestStmt::Check(check) => {
                return unsupported("a `check` statement", Some(check.span));
            }
        }
    }
    let body = tero_ast::Block {
        statements,
        span: decl.body.span,
    };
    let file = l.input.sources.get(decl.span.file);
    let (line, column) = file.line_col(decl.span.start);
    let source = format!("{}:{line}:{column} test {:?}", file.path, decl.name);
    let subst = Subst::of(def, Vec::new());
    let mut f = FnLower::new(l, def, id, source.clone(), subst.clone(), Vec::new());
    let result = f.l.unit_type();
    let failures: Vec<_> =
        f.l.input
            .typed
            .bodies
            .get(&def)
            .map(|facts| facts.fails.iter().copied().collect())
            .unwrap_or_default();
    let fails = f.l.failures_in_order(&failures, &subst)?;
    f.tail_failures = Some(fails.clone());
    let block = f.lower_block(&body, ScopeKind::Source, true, result)?;
    let locals = std::mem::take(&mut f.builder.locals);
    let function = Function {
        name: format!("test {:?}", decl.name),
        instance: InstanceKey {
            source,
            type_args: Vec::new(),
            callback_suspends: Vec::new(),
        },
        kind: FunctionKind::Test,
        span: decl.span,
        params: Vec::new(),
        captures: Vec::new(),
        evidence: Vec::new(),
        result,
        fails,
        suspends: false,
        tail_group: None,
        locals,
        body: block,
    };
    l.functions[id.0 as usize] = Some(function);
    Ok(())
}

fn assemble(mut l: Lowering, entry: FunctionId, tests: Vec<TestEntry>) -> Lowered<Outcome> {
    let mut remap: Vec<Vec<u32>> = Vec::new();
    let mut capabilities = Vec::new();
    for capability in &mut l.capabilities {
        let mut order: Vec<usize> = (0..capability.keys.len()).collect();
        order.sort_by(|a, b| capability.keys[*a].cmp(&capability.keys[*b]));
        let mut mapping = vec![0u32; order.len()];
        for (new, old) in order.iter().enumerate() {
            mapping[*old] = new as u32;
        }
        let mut operations = Vec::new();
        for old in &order {
            operations.push(capability.capability.operations[*old].clone());
        }
        capability.capability.operations = operations;
        remap.push(mapping);
        capabilities.push(capability.capability.clone());
    }
    let mut handlers = Vec::new();
    for (index, entry_handler) in l.handlers.iter().enumerate() {
        let kind = match (entry_handler.host, entry_handler.machine) {
            (Some(host), _) => HandlerKind::Host(host),
            (None, Some(machine)) => HandlerKind::MachineRun(machine),
            (None, None) => {
                let mapping = &remap[entry_handler.capability.0 as usize];
                let mut operations = vec![FunctionId(0); mapping.len()];
                for (old, function) in &entry_handler.operations {
                    operations[mapping[*old] as usize] = *function;
                    if let Some(Some(function_def)) = l.functions.get_mut(function.0 as usize)
                        && let FunctionKind::Operation { handler, .. } = function_def.kind
                    {
                        function_def.kind = FunctionKind::Operation {
                            handler,
                            slot: mapping[*old],
                        };
                    }
                }
                let _ = index;
                HandlerKind::Defined {
                    setup: entry_handler.setup.expect("setup"),
                    environment: entry_handler.environment.expect("environment"),
                    operations,
                    cleanup: entry_handler.cleanup,
                }
            }
        };
        handlers.push(Handler {
            name: entry_handler.name.clone(),
            capability: entry_handler.capability,
            kind,
            span: entry_handler.span,
        });
    }
    let mut machines = Vec::new();
    for (index, slot) in std::mem::take(&mut l.machines).into_iter().enumerate() {
        match slot.machine {
            Some(machine) => machines.push(machine),
            None => return internal(format!("machine {index} was reserved and never lowered")),
        }
    }
    let mut functions = Vec::new();
    for (index, function) in std::mem::take(&mut l.functions).into_iter().enumerate() {
        match function {
            Some(function) => functions.push(function),
            None => return internal(format!("function {index} was reserved and never lowered")),
        }
    }
    remap_slots(&mut functions, &remap);
    for (index, entry_handler) in l.handlers.iter().enumerate() {
        let shared = l
            .handlers
            .iter()
            .filter(|other| other.def == entry_handler.def)
            .count()
            > 1;
        if !shared {
            continue;
        }
        let capability = &capabilities[entry_handler.capability.0 as usize];
        let label = match &capability.tag {
            Some(tag) => format!("[{}<{tag}>]", capability.name),
            None => format!("[{}]", capability.name),
        };
        for function in functions.iter_mut() {
            let belongs = match function.kind {
                FunctionKind::HandlerSetup(handler)
                | FunctionKind::Cleanup(handler)
                | FunctionKind::Operation { handler, .. } => handler.0 as usize == index,
                _ => false,
            };
            if belongs {
                let source = function.instance.source.clone();
                if let Some((head, tail)) = source.split_once('.') {
                    function.instance.source = format!("{head}{label}.{tail}");
                    let rest = function.name.split_once('.').map_or("", |(_, rest)| rest);
                    function.name = format!("{head}{label}.{rest}");
                }
            }
        }
    }
    let mut signature_of_type: HashMap<TypeId, String> = HashMap::new();
    for (index, definition) in l.types.iter().enumerate() {
        if matches!(definition.kind, tero_core::TypeKind::Function { .. }) {
            signature_of_type.insert(TypeId(index as u32), l.signature_key(TypeId(index as u32)));
        }
    }
    let mut program = Program {
        types: l.types.clone(),
        brands: l.brands.clone(),
        capabilities,
        functions,
        handlers,
        machines,
        constants: l.constants.clone(),
        entry,
        tests,
        suites: Vec::new(),
        undecided: l.undecided.clone(),
    };
    let closures: HashMap<FunctionId, ClosureFacts> = l
        .closures
        .iter()
        .map(|(function, info)| {
            (
                *function,
                ClosureFacts {
                    node: info.node,
                    signature: info.signature.clone(),
                },
            )
        })
        .collect();
    let facts = apply(&mut program, &closures, &signature_of_type);
    tero_core::finalize_ownership(&mut program.functions, &program.types, &program.constants);
    if let Err(message) = tero_core::validate(&program) {
        let span = invalid_function(&program, &message).map(|function| function.span);
        return Err(LowerError {
            message: format!("the lowered program is not valid Core: {message}"),
            span,
            unsupported: false,
        });
    }
    let _: Option<(Intrinsic, CapabilityId)> = None;
    Ok((
        program,
        facts.nodes.into_iter().collect(),
        facts.signatures.into_iter().collect(),
    ))
}

fn invalid_function<'a>(program: &'a Program, message: &str) -> Option<&'a Function> {
    let index = message
        .strip_prefix('f')?
        .split(' ')
        .next()?
        .parse::<usize>()
        .ok()?;
    program.functions.get(index)
}
