use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Stop, compile};

pub fn hello_project() -> VirtualProject {
    VirtualProject::new()
        .with_file(
            "project.tero",
            include_str!("../../../programs/hello/project.tero"),
        )
        .with_file(
            "app/mod.tero",
            include_str!("../../../programs/hello/app/mod.tero"),
        )
        .with_file(
            "app/main.tero",
            include_str!("../../../programs/hello/app/main.tero"),
        )
}

#[test]
fn hello_breaks_no_rule() {
    let compilation = compile(&hello_project(), BuildMode::Program, Stop::AfterLower);
    let broken: Vec<String> = compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| !matches!(diagnostic.code, Code::NotImplemented(_)))
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect();
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}
