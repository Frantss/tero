mod error;
mod layout;
mod link;
mod module;

pub use error::EmitError;
pub use layout::{BlockLayout, FieldLayout, Layouts, Repr, Shape, Slot, TypeLayout};
pub use link::{LinkInfo, Site, push_string};
pub use module::{LINK_GLOBAL_STATIC_BASE, LINK_GLOBAL_TABLE_BASE, ModuleBuilder, val_type};

use tero_base::SourceMap;

pub fn emit(program: &tero_core::Program, sources: &SourceMap) -> Result<Vec<u8>, EmitError> {
    let _layouts = Layouts::compute(program);
    let _ = sources;
    Err(EmitError::NotImplemented {
        feature: "program emission",
        span: program
            .functions
            .get(program.entry.0 as usize)
            .map(|entry| entry.span),
    })
}
