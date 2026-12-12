pub mod check;
pub mod core;
pub mod diagnostic;
pub mod js;
pub mod span;
pub mod syntax;

use diagnostic::Diagnostic;

pub fn compile_to_js(source: &str, file: &str) -> Result<String, Vec<Diagnostic>> {
    let program = syntax::parser::parse(source, file)?;
    let checked = check::check(program)?;
    let module = crate::core::lower::lower(&checked);
    Ok(js::emit(&module))
}
