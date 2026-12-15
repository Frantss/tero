use std::convert::Infallible;
use wasm_encoder::reencode::{Error, Reencode, utils};
use wasm_encoder::{CodeSection, GlobalType, ImportSection, Instruction, Module, ValType};

struct CountCopies;

impl Reencode for CountCopies {
    type Error = Infallible;

    fn parse_import_section(
        &mut self,
        imports: &mut ImportSection,
        section: wasmparser::ImportSectionReader<'_>,
    ) -> Result<(), Error<Self::Error>> {
        for (name, val_type) in [("length", ValType::I32), ("bytes", ValType::I64)] {
            imports.import(
                "copies",
                name,
                GlobalType {
                    val_type,
                    mutable: true,
                    shared: false,
                },
            );
        }
        utils::parse_import_section(self, imports, section)
    }

    fn global_index(&mut self, global: u32) -> Result<u32, Error<Self::Error>> {
        Ok(global + 2)
    }

    fn parse_function_body(
        &mut self,
        code: &mut CodeSection,
        body: wasmparser::FunctionBody<'_>,
    ) -> Result<(), Error<Self::Error>> {
        let mut function = self.new_function_with_parsed_locals(&body)?;
        let mut reader = body.get_operators_reader()?;
        while !reader.eof() {
            let op = self.parse_instruction(&mut reader)?;
            if matches!(op, Instruction::MemoryCopy { .. }) {
                function
                    .instructions()
                    .global_set(0)
                    .global_get(1)
                    .global_get(0)
                    .i64_extend_i32_u()
                    .i64_add()
                    .global_set(1)
                    .global_get(0);
            }
            function.instruction(&op);
        }
        code.function(&function);
        Ok(())
    }
}

pub fn instrument(bytes: &[u8]) -> Vec<u8> {
    let mut module = Module::new();
    CountCopies
        .parse_core_module(&mut module, wasmparser::Parser::new(0), bytes)
        .unwrap();
    module.finish()
}
