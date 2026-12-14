use super::{sample as clock, support::*};
use tero_base::Roots;
use tero_core::{BlockEnd, EvidenceRef, Expr, Program};

pub(super) fn invoke_rooted_examples(core: &mut Program) {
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
        r#"from "@tero/host" import {{ Clock, Console, native_clock, native_console, native_tasks }};
{source}
fn main() -> ExitCode {{
    with native_console();
    with native_clock();
    with native_tasks();
    return ExitCode.Success;
}}
"#
    );
    clock::emit_source(&source, Roots::Every, invoke_rooted_examples)
}
