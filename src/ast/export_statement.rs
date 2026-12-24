use std::fmt;

use crate::ast::Expression;

#[derive(Debug, Clone)]
pub struct ExportStatement {
    pub value: Expression,
}

impl fmt::Display for ExportStatement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "export {}", self.value)
    }
}
