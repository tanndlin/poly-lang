use std::fmt;

use crate::{type_check::Type, types::Span};

#[derive(Debug, Clone)]
pub struct Signature {
    pub name: String,
    pub args: Vec<Arg>,
    pub return_type: Type,
    pub span: Span,
}

impl fmt::Display for Signature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let return_type = match &self.return_type {
            Type::Unit => String::new(),
            t => format!(": {t}"),
        };
        write!(
            f,
            "{}({}){}",
            self.name,
            self.args
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            return_type,
        )
    }
}

#[derive(Debug, Clone)]
pub struct Arg {
    pub name: String,
    pub atype: Type,
    #[allow(dead_code, reason = "kept for error messages from the mesh backend")]
    pub span: Span,
}

impl fmt::Display for Arg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.atype)
    }
}
