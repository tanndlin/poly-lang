mod codegen_error;
mod object;

pub use codegen_error::{CodegenError, CodegenErrorKind};
pub use object::{Object, Vertex};

use crate::ast::Program;

impl Program {
    #[allow(clippy::unused_self)]
    pub fn compile(&self) -> Result<Object, CodegenError> {
        todo!("generate a mesh from the program")
    }
}
