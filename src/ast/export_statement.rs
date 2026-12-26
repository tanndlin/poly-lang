use std::fmt;

use crate::{ast::Expression, types::Span};

#[derive(Debug, Clone)]
pub struct ExportStatement {
    /// Tells objects apart when there's more than one
    pub name: Option<String>,
    pub span: Span,
    pub value: Expression,
}

impl fmt::Display for ExportStatement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "export ")?;
        if let Some(name) = &self.name {
            write!(f, "{name} = ")?;
        }
        write!(f, "{}", self.value)
    }
}
