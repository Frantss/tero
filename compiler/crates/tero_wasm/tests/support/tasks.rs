use super::{sample as clock, support::*};
use tero_base::Roots;
use tero_core::{BlockEnd, CapabilityId, EvidenceRef, Expr, HandlerKind, Program};
use tero_library::HostCapability;

fn install_native_tasks(core: &mut Program) {
    let tasks = core
        .capabilities
        .iter()
        .position(|cap| cap.host == Some(HostCapability::Tasks))
        .unwrap();
    let fixture = core
        .handlers
        .iter()
        .position(|h| h.name == "fixture_tasks")
        .unwrap();
    let handler = &mut core.handlers[fixture];
    handler.capability = CapabilityId(tasks as u32);
    handler.kind = HandlerKind::Host(HostCapability::Tasks);
}

pub(super) fn invoke_rooted_examples(core: &mut Program) {
    install_native_tasks(core);
    let target = core
        .functions
        .iter()
        .position(|f| f.name == "exercise")
        .unwrap();
    let needed = core.functions[target].evidence.clone();
    let main = &mut core.functions[core.entry.0 as usize];
    main.suspends = true;
    let mut body = &mut main.body;
    let mut installed = std::collections::HashMap::new();
    for _ in &needed {
        let BlockEnd::Yield(expr) = &mut body.end else {
            panic!("expected a handler installation")
        };
        let Expr::With(with) = expr.as_mut() else {
            panic!("expected a handler installation")
        };
        installed.insert(
            core.handlers[with.handler.0 as usize].capability,
            EvidenceRef::Installed(with.region),
        );
        body = &mut with.body;
    }
    let mut invoke = call(
        target as u32,
        vec![],
        needed.iter().map(|c| installed[c]).collect(),
        main.result,
    );
    invoke.suspends = true;
    invoke.span = body.span;
    body.statements.clear();
    body.end = yield_expr(Expr::Call(invoke));
    core.finalize();
}

pub(super) fn native(source: &str) -> Vec<u8> {
    let source = format!(
        r#"from "@tero/host" import {{ Clock, Console, native_console }};
effect Fixture {{}}
handler fixture_tasks() -> Fixture {{}}
{source}
fn main() -> ExitCode {{
    with native_console();
    with fixture_clock();
    with fixture_tasks();
    return ExitCode.Success;
}}
"#
    );
    clock::emit_with_clock(&source, Roots::Every, invoke_rooted_examples)
}
