use std::fmt;

use crate::error::{At, Spanned};

#[derive(Debug)]
pub enum CodegenErrorKind {
    DidNotExport,
}

impl At for CodegenErrorKind {}

pub type CodegenError = Spanned<CodegenErrorKind>;

impl fmt::Display for CodegenErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            CodegenErrorKind::DidNotExport => write!(f, "Program did not export a shape"),
        }
    }
}
