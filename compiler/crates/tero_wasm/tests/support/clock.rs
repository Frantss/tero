use tero_base::{BuildMode, Roots, VirtualProject};
use tero_driver::{Stop, compile_rooted};

include!("prune.rs");

pub fn fixture(source: &str) -> Vec<u8> {
    emit_source(source, Roots::Entry, |_| {})
}

pub fn emit_source(
    source: &str,
    roots: Roots,
    bind: impl FnOnce(&mut tero_core::Program),
) -> Vec<u8> {
    let project = VirtualProject::new()
        .with_file(
            "project.tero",
            include_str!("../../../../programs/hello/project.tero"),
        )
        .with_file(
            "app/mod.tero",
            include_str!("../../../../programs/hello/app/mod.tero"),
        )
        .with_file("app/main.tero", &prune_imports(source));
    let built = compile_rooted(&project, BuildMode::Program, Stop::AfterLower, roots);
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let mut core = built.core.unwrap();
    bind(&mut core);
    tero_core::validate(&core).unwrap();
    tero_wasm::emit(&core, &built.sources).unwrap()
}
