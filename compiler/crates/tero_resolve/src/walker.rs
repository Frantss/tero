use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use tero_ast::Name;
use tero_base::{FileId, FileKind, Span};
use tero_project::ModuleId;
use tero_rules::{RuleId, expressions, machines, modules, names, prelude, types};

use crate::names::{is_pascal, is_snake};
use crate::state::{LocalFlags, Resolver};
use crate::{DefId, DefKind, LocalId, LocalInfo, LocalKind, Res};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameKind {
    Params,
    Block,
    Arm,
    FunctionValue,
    MachineParameter,
    Fields,
}

impl FrameKind {
    fn grave_rule(self) -> Option<RuleId> {
        match self {
            FrameKind::Block => Some(names::scope::BLOCK),
            FrameKind::Arm => Some(names::scope::ARM),
            FrameKind::FunctionValue => Some(names::scope::FUNCTION_VALUE),
            FrameKind::MachineParameter => Some(names::scope::MACHINE_PARAMETER),
            FrameKind::Params | FrameKind::Fields => None,
        }
    }
}

pub(crate) struct Frame {
    pub kind: FrameKind,
    pub locals: Vec<LocalId>,
    pub pending: HashSet<String>,
}

pub(crate) struct GenericScope {
    pub name: String,
    pub owner: DefId,
    pub index: u32,
}

pub(crate) struct MachineScope {
    pub def: DefId,
}

pub(crate) struct OrGroup {
    pub alternative: usize,
    pub bound: HashMap<String, (LocalId, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Usage {
    Value,
    Callee,
    Qualifier,
    TypeName,
    RecordType,
    StateTarget,
    Handler,
}

#[derive(Clone, Copy)]
pub(crate) struct BindKinds {
    pub top: LocalKind,
    pub nested: LocalKind,
}

impl BindKinds {
    pub(crate) const LET: BindKinds = BindKinds {
        top: LocalKind::Let,
        nested: LocalKind::PatternBinding,
    };
    pub(crate) const PATTERN: BindKinds = BindKinds {
        top: LocalKind::PatternBinding,
        nested: LocalKind::PatternBinding,
    };
    pub(crate) const SETUP: BindKinds = BindKinds {
        top: LocalKind::HandlerSetup,
        nested: LocalKind::HandlerSetup,
    };
}

pub(crate) struct Walker<'r, 'a> {
    pub r: &'r mut Resolver<'a>,
    pub owner: DefId,
    pub file: FileId,
    pub file_kind: FileKind,
    pub module: ModuleId,
    pub library: bool,
    pub frames: Vec<Frame>,
    pub bound: HashMap<String, Vec<LocalId>>,
    pub grave: HashMap<String, RuleId>,
    pub generics: Vec<GenericScope>,
    pub machine: Option<MachineScope>,
    pub or_groups: Vec<OrGroup>,
    pub event_arm: bool,
}

impl<'r, 'a> Walker<'r, 'a> {
    pub(crate) fn new(r: &'r mut Resolver<'a>, owner: DefId) -> Walker<'r, 'a> {
        let def = r.def(owner);
        let (file, module) = (def.file, def.module);
        let file_kind = r.sources.get(file).kind;
        let library = r.is_library(file);
        Walker {
            r,
            owner,
            file,
            file_kind,
            module,
            library,
            frames: Vec::new(),
            bound: HashMap::new(),
            grave: HashMap::new(),
            generics: Vec::new(),
            machine: None,
            or_groups: Vec::new(),
            event_arm: false,
        }
    }

    pub(crate) fn report(&mut self, rule: RuleId, span: Span, message: impl Into<String>) {
        self.r.report(rule, span, message);
    }

    pub(crate) fn push(&mut self, kind: FrameKind) {
        self.frames.push(Frame {
            kind,
            locals: Vec::new(),
            pending: HashSet::new(),
        });
    }

    pub(crate) fn pop(&mut self) {
        let frame = self.frames.pop().expect("a frame to pop");
        let grave_rule = frame.kind.grave_rule();
        let mut unused = Vec::new();
        for id in &frame.locals {
            let info = &self.r.out.locals[id.0 as usize];
            let flags = self.r.flags[id.0 as usize];
            if let Some(rule) = grave_rule {
                self.grave.insert(info.name.clone(), rule);
            }
            if flags.used || flags.quiet || self.library {
                continue;
            }
            let rule = match info.kind {
                LocalKind::Parameter
                | LocalKind::FunctionValueParameter
                | LocalKind::OperationParameter => names::unused::PARAMETER,
                LocalKind::Let | LocalKind::PatternBinding | LocalKind::HandlerSetup => {
                    names::unused::BINDING
                }
                LocalKind::StateField => continue,
            };
            unused.push((info.span, rule, info.name.clone(), info.kind));
        }
        for id in frame.locals.iter().rev() {
            let name = &self.r.out.locals[id.0 as usize].name;
            if let Some(stack) = self.bound.get_mut(name) {
                stack.pop();
            }
        }
        unused.sort_by_key(|(span, ..)| span.start);
        for (span, rule, name, kind) in unused {
            let message = match kind {
                LocalKind::Parameter
                | LocalKind::FunctionValueParameter
                | LocalKind::OperationParameter => format!(
                    "the parameter `{name}` is never used; write `_` for a parameter that isn't needed"
                ),
                _ => format!("the name `{name}` is never used"),
            };
            self.report(rule, span, message);
        }
    }

    pub(crate) fn current_frame(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("an open frame")
    }

    pub(crate) fn quiet_from(&mut self, first: usize) {
        for flags in &mut self.r.flags[first..] {
            flags.quiet = true;
        }
    }

    pub(crate) fn local_count(&self) -> usize {
        self.r.out.locals.len()
    }

    pub(crate) fn find_bound(&self, text: &str) -> Option<LocalId> {
        self.bound.get(text).and_then(|stack| stack.last()).copied()
    }

    pub(crate) fn lookup_local(&mut self, text: &str) -> Option<LocalId> {
        let id = self.find_bound(text)?;
        self.r.flags[id.0 as usize].used = true;
        Some(id)
    }

    pub(crate) fn top_value_conflict(&self, text: &str) -> bool {
        self.r
            .lookup_top(self.file, self.module, text)
            .is_some_and(|def| {
                let def = self.r.def(def);
                def.namespace.is_none()
                    && matches!(
                        def.kind,
                        DefKind::Function
                            | DefKind::Constant
                            | DefKind::Handler
                            | DefKind::HandlerGroup
                    )
            })
    }

    pub(crate) fn declare(&mut self, name: &Name, kind: LocalKind) -> LocalId {
        let mut quiet = false;
        if !is_snake(&name.text) {
            self.report(
                names::case::SNAKE,
                name.span,
                format!("the value name `{}` must be snake_case", name.text),
            );
        }
        if let Some(earlier) = self.find_bound(&name.text) {
            let earlier_info = &self.r.out.locals[earlier.0 as usize];
            let earlier_span = earlier_info.span;
            let earlier_kind = earlier_info.kind;
            let rule = if kind == LocalKind::FunctionValueParameter {
                names::shadow::FUNCTION_VALUE
            } else if earlier_kind == LocalKind::StateField && self.event_arm {
                machines::on::NO_SHADOW
            } else {
                names::shadow::NONE
            };
            self.r.report_with_label(
                rule,
                name.span,
                format!("`{}` is already bound here", name.text),
                earlier_span,
                "the earlier binding",
            );
            self.r.flags[earlier.0 as usize].quiet = true;
            quiet = true;
        } else if kind != LocalKind::StateField && self.top_value_conflict(&name.text) {
            self.report(
                names::shadow::TOP_LEVEL,
                name.span,
                format!("`{}` is the name of a top-level declaration", name.text),
            );
            quiet = true;
        }
        let id = LocalId(self.r.out.locals.len() as u32);
        self.r.out.locals.push(LocalInfo {
            id,
            name: name.text.clone(),
            kind,
            owner: self.owner,
            span: name.span,
        });
        self.r.flags.push(LocalFlags { used: false, quiet });
        self.r.out.binders.insert(name.id, id);
        self.current_frame().locals.push(id);
        self.bound.entry(name.text.clone()).or_default().push(id);
        id
    }

    pub(crate) fn set_pending(&mut self, names: HashSet<String>) {
        self.current_frame().pending = names;
    }

    pub(crate) fn settle(&mut self, names: &HashSet<String>) {
        let frame = self.current_frame();
        for name in names {
            frame.pending.remove(name);
        }
    }

    pub(crate) fn scope_defs(&self) -> Rc<Vec<DefId>> {
        self.r.defs_in_scope(self.file, self.module)
    }

    fn state_in_scope(&self, text: &str) -> bool {
        self.scope_defs().iter().copied().any(|def| {
            self.r.def(def).kind == DefKind::Machine
                && self.r.out.members.contains_key(&(def, text.to_string()))
        })
    }

    fn variant_in_scope(&self, text: &str) -> bool {
        self.scope_defs().iter().copied().any(|def| {
            self.r.def(def).kind == DefKind::Type
                && self.r.out.members.contains_key(&(def, text.to_string()))
        })
    }

    fn imported_by_sibling_file(&self, text: &str) -> bool {
        self.r
            .module_files
            .get(&self.module)
            .into_iter()
            .flatten()
            .filter(|file| **file != self.file)
            .any(|file| {
                self.r
                    .imports
                    .get(file)
                    .is_some_and(|table| table.contains_key(text))
            })
    }

    pub(crate) fn unresolved(&mut self, name: &Name, usage: Usage) {
        let text = name.text.as_str();
        if self
            .r
            .failed_imports
            .get(&self.file)
            .is_some_and(|names| names.contains(text))
        {
            return;
        }
        if self.frames.iter().any(|frame| frame.pending.contains(text)) {
            self.report(
                names::scope::LET,
                name.span,
                format!("`{text}` is not in scope in its own `let` statement or before it"),
            );
            return;
        }
        if let Some(&rule) = self.grave.get(text) {
            let message = if rule == names::scope::BLOCK {
                format!("`{text}` was bound in a block that has ended")
            } else if rule == names::scope::ARM {
                format!("`{text}` was bound by another match arm's pattern")
            } else if rule == names::scope::FUNCTION_VALUE {
                format!("`{text}` is a parameter of a function value that has ended")
            } else {
                format!("`{text}` is a machine parameter, which only `initial` can read")
            };
            self.report(rule, name.span, message);
            return;
        }
        if usage == Usage::StateTarget {
            self.report(
                names::scope::STATE_NAME,
                name.span,
                format!("the machine has no state `{text}`"),
            );
            return;
        }
        if is_pascal(text) && matches!(usage, Usage::Value | Usage::RecordType) {
            if self.state_in_scope(text) {
                self.report(
                    names::scope::STATE_NAME,
                    name.span,
                    format!("the state `{text}` must be qualified by its machine's name outside the machine"),
                );
                return;
            }
            if self.variant_in_scope(text) {
                self.report(
                    types::variant::QUALIFIED,
                    name.span,
                    format!("the variant `{text}` must be qualified by its type"),
                );
                return;
            }
        }
        if self.imported_by_sibling_file(text) {
            self.report(
                names::scope::IMPORT_FILE,
                name.span,
                format!("`{text}` is imported in another file of this module, and an import counts only in its own file"),
            );
            return;
        }
        if self.r.declared_elsewhere(self.module, text) {
            let rule = if matches!(usage, Usage::Callee | Usage::Qualifier) {
                modules::import::TYPE_NAMESPACE
            } else {
                prelude::NO_IMPORT
            };
            self.report(
                rule,
                name.span,
                format!("`{text}` comes from another module and is not imported"),
            );
            return;
        }
        if usage == Usage::Callee {
            self.report(
                expressions::call::QUALIFIED,
                name.span,
                format!("`{text}` is no free function in scope; a function that belongs to a type, a capability or a machine is called through its name"),
            );
            return;
        }
        self.report(
            names::scope::UNKNOWN,
            name.span,
            format!("`{text}` is not declared in this module, not imported and not in the prelude"),
        );
    }

    pub(crate) fn value_name(&mut self, name: &Name) {
        if self.machine.is_some() && name.text == "context" {
            self.r.out.names.insert(name.id, Res::Context);
            return;
        }
        if let Some(local) = self.lookup_local(&name.text) {
            self.r.out.names.insert(name.id, Res::Local(local));
            return;
        }
        if let Some(machine) = &self.machine
            && let Some(state) = self.r.out.members.get(&(machine.def, name.text.clone()))
        {
            self.r.out.names.insert(name.id, Res::Def(*state));
            return;
        }
        if let Some(def) = self.r.lookup_top(self.file, self.module, &name.text) {
            self.r.out.names.insert(name.id, Res::Def(def));
            if self.r.def(def).kind != DefKind::Constant {
                self.report(
                    expressions::call::FUNCTION_VALUE,
                    name.span,
                    format!(
                        "`{}` is a declaration, not a value; where a function value is expected, write one",
                        name.text
                    ),
                );
            }
            return;
        }
        self.unresolved(name, Usage::Value);
    }

    pub(crate) fn top_name(&mut self, name: &Name, usage: Usage) -> Option<DefId> {
        if matches!(usage, Usage::TypeName | Usage::Qualifier)
            && let Some(generic) = self.generics.iter().rev().find(|g| g.name == name.text)
        {
            let res = Res::TypeParam {
                owner: generic.owner,
                index: generic.index,
            };
            self.r.out.names.insert(name.id, res);
            return None;
        }
        match self.r.lookup_top(self.file, self.module, &name.text) {
            Some(def) => {
                self.r.out.names.insert(name.id, Res::Def(def));
                Some(def)
            }
            None => {
                self.unresolved(name, usage);
                None
            }
        }
    }
}
