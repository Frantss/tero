use std::collections::HashMap;

use tero_ast::{Item, WithClause};
use tero_base::Origin;
use tero_core::{CapabilityId, InstanceKey};
use tero_resolve::{DefId, DefKind, Res};
use tero_types::{CapRef, Instance, Ty, WithSource};

use crate::state::{Lowered, Lowering, Subst, Work};

pub fn root_every_declaration(l: &mut Lowering) -> Lowered<()> {
    let input = l.input;
    let mut operations: HashMap<DefId, Vec<DefId>> = HashMap::new();
    for def in &input.resolved.defs {
        if let DefKind::Operation { effect, .. } = def.kind {
            operations.entry(effect).or_default().push(def.id);
        }
    }
    for instance in &input.typed.reachable {
        let def = l.def(instance.def);
        if def.intrinsic.is_some() || l.input.sources.get(def.file).origin != Origin::User {
            continue;
        }
        match def.kind {
            DefKind::Function => root_function(l, instance)?,
            DefKind::Handler => root_handler(l, instance.def, &operations)?,
            DefKind::HandlerGroup => root_group(l, instance.def, &operations)?,
            _ => {}
        }
    }
    for def in &input.resolved.defs {
        if input.sources.get(def.file).origin != Origin::User {
            continue;
        }
        match def.kind {
            DefKind::Constant => {
                l.constant(def.id)?;
            }
            DefKind::Machine => {
                l.machine_id(def.id);
            }
            _ => {}
        }
    }
    Ok(())
}

fn root_function(l: &mut Lowering, instance: &Instance) -> Lowered<()> {
    if l.function_decl(instance.def)?.body.is_none() {
        return Ok(());
    }
    let mut type_args = Vec::new();
    for arg in &instance.type_args {
        type_args.push(l.ty(*arg, &Subst::default())?);
    }
    let typed = l.input.typed;
    let callbacks = typed.signatures.get(&instance.def).map_or(0, |signature| {
        signature
            .params
            .iter()
            .filter(|param| matches!(typed.types.get(**param), Ty::Function { .. }))
            .count()
    });
    let key = InstanceKey {
        source: l.qualified_name(instance.def),
        definition: Some(instance.def.0),
        type_args: type_args.clone(),
        callback_suspends: vec![false; callbacks],
    };
    if l.instances.contains_key(&key) {
        return Ok(());
    }
    let id = l.reserve_function(None);
    l.instances.insert(key, id);
    l.queue.push_back(Work::Declared {
        id,
        def: instance.def,
        type_args,
        bits: vec![false; callbacks],
    });
    Ok(())
}

fn root_handler(
    l: &mut Lowering,
    def: DefId,
    operations: &HashMap<DefId, Vec<DefId>>,
) -> Lowered<()> {
    let decl = l.handler_decl(def)?;
    if decl.body.is_none() {
        return Ok(());
    }
    let Some(Res::Def(effect)) = l.input.resolved.res(decl.capability.id) else {
        return Ok(());
    };
    let capability = l.capability(CapRef {
        capability: effect,
        tag: None,
    });
    l.handler(def, capability)?;
    reserve_operations(
        l,
        capability,
        operations.get(&effect).map_or(&[], Vec::as_slice),
    )
}

fn reserve_operations(
    l: &mut Lowering,
    capability: CapabilityId,
    operations: &[DefId],
) -> Lowered<()> {
    let typed = l.input.typed;
    for operation in operations {
        let Some(signature) = typed.signatures.get(operation) else {
            continue;
        };
        if signature.type_params > 0 {
            continue;
        }
        let subst = Subst::of(*operation, Vec::new());
        l.operation_slot(capability, *operation, Vec::new(), Vec::new(), |l| {
            let mut params = Vec::new();
            for param in &signature.params {
                params.push(l.ty(*param, &subst)?);
            }
            let result = l.ty(signature.result, &subst)?;
            let fails = l.failures_in_order(&signature.fails, &subst)?;
            Ok((params, result, fails))
        })?;
    }
    Ok(())
}

fn root_group(
    l: &mut Lowering,
    def: DefId,
    operations: &HashMap<DefId, Vec<DefId>>,
) -> Lowered<()> {
    let Item::HandlerGroup(group) = l.item(def) else {
        return Ok(());
    };
    let lines: Vec<&WithClause> = group.installs.iter().collect();
    let typed = l.input.typed;
    for line in lines {
        let Some(info) = typed.withs.get(&line.id) else {
            continue;
        };
        let (WithSource::Handler(handler), Some(provided)) =
            (info.source, info.provides.first().copied())
        else {
            continue;
        };
        let capability = l.capability(provided);
        l.handler(handler, capability)?;
        reserve_operations(
            l,
            capability,
            operations
                .get(&provided.capability)
                .map_or(&[], Vec::as_slice),
        )?;
    }
    Ok(())
}
