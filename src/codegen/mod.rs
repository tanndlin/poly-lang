mod codegen_error;

pub use codegen_error::{CodegenError, CodegenErrorKind};

use crate::ast::Program;

impl Program {
    #[allow(clippy::unused_self)]
    pub fn compile(&self) -> Result<String, CodegenError> {
        todo!("generate a mesh from the program")
    }
}
