use std::fmt;

use crate::{
    ast::{Block, Range},
    type_check::Type,
    types::Span,
};

#[derive(Debug, Clone)]
pub struct ForLoop {
    pub ident: String,
    #[allow(dead_code, reason = "kept for error messages from the mesh backend")]
    pub span: Span,
    pub ident_type: Option<Type>,
    pub range: Range,
    pub block: Block,
}

impl fmt::Display for ForLoop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "for {} in {} {{\n{}\n}}",
            self.ident, self.range, self.block
        )
    }
}
