use std::collections::HashMap;

use tero_ast::{Item, NodeId};
use tero_library::StdModule;
use tero_project::ModuleKind;
use tero_resolve::{DefId, DefKind, ItemRef, LocalId, Res};
use tero_types::{Builtins, TyId, TypeDefKind, TypedProgram};

use crate::CheckInput;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ItemClass {
    Type,
    Function,
    Constant,
    Effect,
    Handler,
    HandlerGroup,
    Machine,
    Test,
    Suite,
}

impl ItemClass {
    fn of_def(kind: DefKind) -> Option<ItemClass> {
        Some(match kind {
            DefKind::Type => ItemClass::Type,
            DefKind::Function => ItemClass::Function,
            DefKind::Constant => ItemClass::Constant,
            DefKind::Effect => ItemClass::Effect,
            DefKind::Handler => ItemClass::Handler,
            DefKind::HandlerGroup => ItemClass::HandlerGroup,
            DefKind::Machine => ItemClass::Machine,
            DefKind::Test => ItemClass::Test,
            DefKind::Suite => ItemClass::Suite,
            _ => return None,
        })
    }

    pub(crate) fn of_item(item: &Item) -> ItemClass {
        match item {
            Item::Type(_) => ItemClass::Type,
            Item::Function(_) => ItemClass::Function,
            Item::Constant(_) => ItemClass::Constant,
            Item::Effect(_) => ItemClass::Effect,
            Item::Handler(_) => ItemClass::Handler,
            Item::HandlerGroup(_) => ItemClass::HandlerGroup,
            Item::Machine(_) => ItemClass::Machine,
            Item::Test(_) => ItemClass::Test,
            Item::Suite(_) => ItemClass::Suite,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct ItemIndex {
    by_item: HashMap<(ItemRef, ItemClass), DefId>,
}

impl ItemIndex {
    pub(crate) fn build(input: &CheckInput) -> ItemIndex {
        let mut by_item = HashMap::new();
        for def in &input.resolved.defs {
            if let Some(class) = ItemClass::of_def(def.kind) {
                by_item.insert((def.item, class), def.id);
            }
        }
        ItemIndex { by_item }
    }

    pub(crate) fn def_of(
        &self,
        file_index: usize,
        item_index: usize,
        item: &Item,
    ) -> Option<DefId> {
        let item_ref = ItemRef {
            file_index: file_index as u32,
            item_index: item_index as u32,
        };
        self.by_item
            .get(&(item_ref, ItemClass::of_item(item)))
            .copied()
    }
}

pub(crate) fn resolve_builtins(input: &CheckInput) -> Option<Builtins> {
    let prelude = input
        .graph
        .modules
        .iter()
        .find(|module| module.kind == ModuleKind::Standard(StdModule::Prelude))?
        .id;
    let find = |name: &str, kind: DefKind| -> Option<DefId> {
        input
            .resolved
            .defs
            .iter()
            .find(|def| {
                def.module == prelude
                    && def.namespace.is_none()
                    && def.name == name
                    && def.kind == kind
            })
            .map(|def| def.id)
    };
    let ty = |name: &str| find(name, DefKind::Type);
    Some(Builtins {
        bool: ty("Bool")?,
        int: ty("Int")?,
        float: ty("Float")?,
        decimal: ty("Decimal")?,
        string: ty("String")?,
        unit: ty("Unit")?,
        never: ty("Never")?,
        array: ty("Array")?,
        map: ty("Map")?,
        set: ty("Set")?,
        non_zero: ty("NonZero")?,
        option: ty("Option")?,
        result: ty("Result")?,
        ordering: ty("Ordering")?,
        exit_code: ty("ExitCode")?,
        instant: ty("Instant")?,
        zoned_date_time: ty("ZonedDateTime")?,
        date_time: ty("DateTime")?,
        date: ty("Date")?,
        time: ty("Time")?,
        year_month: ty("YearMonth")?,
        month_day: ty("MonthDay")?,
        duration: ty("Duration")?,
        time_zone: ty("TimeZone")?,
        machine: ty("Machine")?,
        address: ty("Address")?,
        snapshot: ty("Snapshot")?,
        final_snapshot: ty("FinalSnapshot")?,
        tasks: find("Tasks", DefKind::Effect)?,
        timed_out: ty("TimedOut")?,
        machine_ended: ty("MachineEnded")?,
        temporal_failure: ty("TemporalFailure")?,
    })
}

pub(crate) fn res_of(input: &CheckInput, node: NodeId) -> Option<Res> {
    input.resolved.names.get(&node).copied()
}

pub(crate) fn local_binder(input: &CheckInput, node: NodeId) -> Option<LocalId> {
    input.resolved.binders.get(&node).copied()
}

pub(crate) fn is_sum(typed: &TypedProgram, ty: TyId) -> bool {
    match typed.types.get(ty) {
        tero_types::Ty::Named { def, .. } => matches!(
            typed.type_defs.get(def).map(|info| &info.kind),
            Some(TypeDefKind::Sum(_))
        ),
        _ => false,
    }
}
