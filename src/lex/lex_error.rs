use std::fmt;

use crate::error::{At, Spanned};

#[derive(Debug)]
pub enum LexErrorKind {
    UnknownCharacter(char),
    NumberTooLarge(String),
}

impl At for LexErrorKind {}

pub type LexError = Spanned<LexErrorKind>;

impl fmt::Display for LexErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LexErrorKind::UnknownCharacter(c) => write!(f, "Unknown character ({c})"),
            LexErrorKind::NumberTooLarge(n) => write!(f, "Number too large ({n})"),
        }
    }
}
