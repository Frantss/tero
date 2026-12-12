mod emitter;
mod literal;
mod names;

use crate::core::ir::Module;

use emitter::Emitter;
use names::LocalNames;

const RUNTIME: &str = include_str!("runtime.js");

pub fn emit(module: &Module) -> String {
    let names = LocalNames::collect(module);
    let mut emitter = Emitter::new(&names);
    for line in RUNTIME.trim_end().lines() {
        emitter.line(line);
    }
    for function in &module.functions {
        emitter.blank_line();
        emitter.function(function);
    }
    for handler in &module.handlers {
        emitter.blank_line();
        emitter.handler(handler);
    }
    emitter.blank_line();
    emitter.line("runtime.run($function_main);");
    emitter.finish()
}

#[cfg(test)]
mod tests;
