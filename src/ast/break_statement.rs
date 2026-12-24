use std::fmt;

use crate::types::Span;

#[derive(Debug, Clone)]
pub struct BreakStatement {
    #[allow(dead_code, reason = "kept for error messages from the mesh backend")]
    pub span: Span,
}

impl fmt::Display for BreakStatement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "break")
    }
}
