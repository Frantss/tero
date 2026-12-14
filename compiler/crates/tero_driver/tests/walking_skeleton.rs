use tero_base::{Code, Pass, VirtualProject};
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
fn hello_reports_the_first_missing_pass() {
    let compilation = compile(&hello_project(), Stop::AfterLower);
    assert!(compilation.core.is_none());
    let first = compilation.diagnostics.first().expect("a diagnostic");
    assert_eq!(first.code, Code::NotImplemented(Pass::Lex));
}
