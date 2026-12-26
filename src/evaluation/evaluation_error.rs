use std::fmt;

use crate::{
    error::{At, Spanned},
    evaluation::scope::MAX_CALL_DEPTH,
};

#[derive(Debug)]
pub enum EvaluationErrorKind {
    DidNotExport,
    /// More than one export with this name, or without a name
    DuplicateExport(Option<String>),
    NotAVariable(String),
    /// A global that was used inside a function
    NotInFunction(String),
    OutsideFunction,
    TooManyCalls,
}

impl At for EvaluationErrorKind {}

pub type EvaluationError = Spanned<EvaluationErrorKind>;

impl fmt::Display for EvaluationErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvaluationErrorKind::DidNotExport => write!(f, "Program did not export a shape"),
            EvaluationErrorKind::DuplicateExport(Some(name)) => write!(
                f,
                "'{name}' is exported more than once (upper and lower case count as the same)"
            ),
            EvaluationErrorKind::DuplicateExport(None) => write!(
                f,
                "Only one export can go without a name, name this one with 'export name = ...'"
            ),
            EvaluationErrorKind::NotAVariable(name) => write!(f, "'{name}' is not a variable"),
            EvaluationErrorKind::NotInFunction(name) => write!(
                f,
                "Functions can't use variables from outside, pass '{name}' as an argument instead"
            ),
            EvaluationErrorKind::OutsideFunction => {
                write!(f, "return used outside of a function")
            }
            EvaluationErrorKind::TooManyCalls => {
                write!(f, "More than {MAX_CALL_DEPTH} calls inside each other")
            }
        }
    }
}
