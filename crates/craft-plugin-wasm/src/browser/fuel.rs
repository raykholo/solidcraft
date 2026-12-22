//! One shared instruction budget for every core instance in a component invocation.
use wasm_encoder::{
    reencode::{self, Reencode},
    *,
};

struct Meter {
    imported: u32,
    inserted: bool,
}
impl Meter {
    fn import(&mut self, imports: &mut ImportSection) {
        imports.import("craft:fuel", "remaining", EntityType::Global(GlobalType { val_type: ValType::I64, mutable: true, shared: false }));
        self.inserted = true;
    }
}
impl Reencode for Meter {
    type Error = std::convert::Infallible;
    fn global_index(&mut self, index: u32) -> Result<u32, reencode::Error<Self::Error>> {
        Ok(if index >= self.imported { index + 1 } else { index })
    }
    fn parse_import_section(
        &mut self,
        imports: &mut ImportSection,
        section: wasmparser::ImportSectionReader<'_>,
    ) -> Result<(), reencode::Error<Self::Error>> {
        reencode::utils::parse_import_section(self, imports, section)?;
        self.import(imports);
        Ok(())
    }
    fn intersperse_section_hook(
        &mut self,
        module: &mut Module,
        _after: Option<SectionId>,
        before: Option<SectionId>,
    ) -> Result<(), reencode::Error<Self::Error>> {
        if !self.inserted && before.is_none_or(|id| (id as u8) > (SectionId::Import as u8)) {
            let mut imports = ImportSection::new();
            self.import(&mut imports);
            module.section(&imports);
        }
        Ok(())
    }
    fn parse_function_body(&mut self, code: &mut CodeSection, body: wasmparser::FunctionBody<'_>) -> Result<(), reencode::Error<Self::Error>> {
        let mut function = self.new_function_with_parsed_locals(&body)?;
        let mut reader = body.get_operators_reader()?;
        while !reader.eof() {
            use wasmparser::Operator as Op;
            // What the desktop's engine counts as free is free here too, so a limit means the same
            // in both. A loop still pays: only a branch, which costs one, repeats its body.
            let free = matches!(
                reader.clone().read()?,
                Op::Nop | Op::Drop | Op::Block { .. } | Op::Loop { .. } | Op::Unreachable | Op::Return | Op::Else | Op::End
            );
            if !free {
                // The check precedes subtraction, so an exhausted unsigned budget cannot wrap.
                for instruction in [
                    Instruction::GlobalGet(self.imported),
                    Instruction::I64Eqz,
                    Instruction::If(BlockType::Empty),
                    Instruction::Unreachable,
                    Instruction::End,
                    Instruction::GlobalGet(self.imported),
                    Instruction::I64Const(1),
                    Instruction::I64Sub,
                    Instruction::GlobalSet(self.imported),
                ] {
                    function.instruction(&instruction);
                }
            }
            function.instruction(&self.parse_instruction(&mut reader)?);
        }
        code.function(&function);
        Ok(())
    }
}
pub(super) fn instrument(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut imported = 0;
    for payload in wasmparser::Parser::new(0).parse_all(bytes) {
        if let wasmparser::Payload::ImportSection(section) = payload.map_err(|e| e.to_string())? {
            for import in section.into_imports() {
                if matches!(import.map_err(|e| e.to_string())?.ty, wasmparser::TypeRef::Global(_)) {
                    imported += 1;
                }
            }
        }
    }
    let mut module = Module::new();
    Meter { imported, inserted: false }.parse_core_module(&mut module, wasmparser::Parser::new(0), bytes).map_err(|e| e.to_string())?;
    Ok(module.finish())
}
