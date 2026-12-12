use crate::core::ir::Program;

pub const RUNTIME_FILES: [(&str, &str); 8] = [
    ("values.js", include_str!("runtime/values.js")),
    ("collections.js", include_str!("runtime/collections.js")),
    ("effects.js", include_str!("runtime/effects.js")),
    ("scheduler.js", include_str!("runtime/scheduler.js")),
    ("tasks.js", include_str!("runtime/tasks.js")),
    ("machines.js", include_str!("runtime/machines.js")),
    ("host.js", include_str!("runtime/host.js")),
    ("natives.js", include_str!("runtime/natives.js")),
];

pub fn runtime_source() -> String {
    let mut source = String::from("const runtime = (() => {\nconst runtime = { natives: {}, handlers: {} };\n");
    for (_, text) in RUNTIME_FILES {
        source.push_str(text);
        source.push('\n');
    }
    source.push_str("return runtime;\n})();\n");
    source
}

pub fn emit(program: &Program) -> String {
    let _ = program;
    todo!("emit the runtime, hoisted constants, every function, handler and machine, then runtime.run")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_source_wraps_every_file() {
        let source = runtime_source();
        assert!(source.starts_with("const runtime = (() => {"));
        assert!(source.trim_end().ends_with("})();"));
    }
}
