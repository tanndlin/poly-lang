use std::fmt;

use crate::error::{At, Spanned};

#[derive(Debug)]
pub enum EvaluationErrorKind {
    DidNotExport,
    NotAVariable(String),
}

impl At for EvaluationErrorKind {}

pub type EvaluationError = Spanned<EvaluationErrorKind>;

impl fmt::Display for EvaluationErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvaluationErrorKind::DidNotExport => write!(f, "Program did not export a shape"),
            EvaluationErrorKind::NotAVariable(name) => write!(f, "'{name}' is not a variable"),
        }
    }
}
